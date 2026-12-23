#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! ANM manager: file slots, script start, tint, DrawByMode / Draw3DWorld world-matrix prepare (03 §2.4; 05 §8–§9, §12; 06 §11.2).

use crate::spriteengine::{self, Sprite, VmFlags};
use crate::core::content::LogicView;
use crate::core::types::D3dColor;

// Draws and texture uploads go to the core `Recorder`.
use crate::stage::{Camera, Mat4};
use crate::out::drawlist::{Recorder, TexId};
use anyhow::{Result, ensure};
use std::sync::Arc;

// Linear vertex fog (06 §10.1): f = clamp((far − z) / (far − near), 0, 1) on eye-space z (no range fog); RGB bytes.
#[derive(Clone, Copy, Debug)]
pub struct Fog {
    pub near: f32,
    pub far: f32,
    pub color: [u8; 3],
}

// ANM file slots 0..24; index ≥ 25 is an error.
pub const SLOTS: usize = 25;

// Low word of a slot / script number, the original's i16 fields vm+0x204 / vm+0x21A.
fn lo16_index(v: usize) -> i16 {
    (v as u16).cast_signed()
}

// Runtime sprite record, reduced to texture, normalised UV rect (u0, v0, u1, v1) and logical size.
#[derive(Clone, Copy, Debug)]
pub struct SpriteData {
    pub tex: TexId,
    pub uv: [f32; 4],
    pub w: f32,
    pub h: f32,
}

// Loaded-file record at SpriteEngine + 0x24 + slot × 0x1C: cumulative sprite and script arrays.
// Clone shares the parsed scripts (`Arc`, copied on the first literal-destination write, 05 §3); `textures` are
// handles only, so a clone's unload frees the renderer textures of both copies.
#[derive(Clone)]
pub struct AnmLoaded {
    pub name: String,
    pub sprites: Vec<SpriteData>,
    pub scripts: Vec<Arc<Script>>,
    textures: Vec<TexId>,
}

#[derive(Clone)]
pub struct SpriteEngine {
    slots: [Option<AnmLoaded>; SLOTS],
    // Global game speed used by the VM timers, 1.0 in normal play.
    pub speed: f32,
    // App flag 0x20 (App+0x1A4): set by ECL native 29, never cleared (the App survives a
    // restart, 00 §2); every Timer::operator-- reads it next to `speed`.
    pub slowdown_restore: bool,
    pub vm_counter: u32,
    // Global screen offset SpriteEngine +0x1C/+0x20, written by the screen-shake effect.
    pub screen_offset: [f32; 2],
    // Global tint D3DCOLOR at SpriteEngine+0, enabled by +4; 0x80 per channel is neutral.
    pub tint: u32,
    pub tint_on: bool,
    // Stage tint request +0x6468 (06 §10.2 step 3), applied at the next Stage::OnDraw.
    pub stage_tint: Option<u32>,
    // Stage flag +0x646C "a bomb drew this frame" (14 §1.3).
    pub bomb_drew: bool,
    // Camera used by VMs with flag bit 15.
    pub stage_camera: Option<Camera>,
    // 0x4EA3F4 = g_Stage+0x63C4: normalised camera-right vector written by Stage::SetupCamera every frame.
    pub cam_right: [f32; 3],
    // The blend / texture / texture-matrix caches +0x24C0 / +0x24BC / +0x24C8 are emit state: `Recorder::anm`.
    // Port-only: texture entries loaded so far; paces the loading screen (gamemgr `loading_total`).
    pub entries_loaded: u32,
    // Pending SpriteEngine::SetPendingCopy request +0x2A252C (12 §3): the destination sprite rect at queue time.
    pub capture_req: Option<SpriteData>,
}

// A global tint D3DCOLOR a draw-phase step drew under and turned off (or replaced) before its emit runs;
// the emit applies it to VM copies. Each channel × tint >> 7, alpha included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint(pub u32);

impl Tint {
    // RGBA colour under the tint.
    pub fn rgba(self, mut rgba: [u8; 4]) -> [u8; 4] {
        let t = D3dColor(self.0);
        let tc = [t.r(), t.g(), t.b(), t.a()];
        for k in 0..4 {
            rgba[k] = ((u32::from(rgba[k]) * u32::from(tc[k])) >> 7).min(255) as u8;
        }
        rgba
    }

    // A lone vertex alpha (ring strip).
    pub fn alpha(self, a: u8) -> u8 {
        self.rgba([0, 0, 0, a])[3]
    }

    // A copy that draws under this tint while the global tint is off: EmitQuad's colour (colour2 with bit 17, else
    // colour), tinted, goes into colour2 + bit 17, so the alpha-0 skip still tests the untinted primary colour.
    pub fn vm(self, vm: &Sprite) -> Sprite {
        use spriteengine::*;
        let c = if vm.has(VmFlags::COLOR2) {
            vm.color2
        } else {
            vm.color
        };
        let [r, g, b, a] = self.rgba([c[R], c[G], c[B], c[A]]);
        let mut v = vm.clone();
        (v.color2[R], v.color2[G], v.color2[B], v.color2[A]) = (r, g, b, a);
        v.insert(VmFlags::COLOR2);
        v
    }
}

impl Default for SpriteEngine {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            speed: 1.0,
            slowdown_restore: false,
            vm_counter: 0,
            screen_offset: [0.0; 2],
            tint: 0x8080_8080,
            tint_on: false,
            stage_tint: None,
            bomb_drew: false,
            stage_camera: None,
            cam_right: [0.0; 3],
            entries_loaded: 0,
            capture_req: None,
        }
    }
}

impl SpriteEngine {
    // SpriteEngine::PreloadAnmFile 0x465860 + SpriteEngine::LoadAnmSprites 0x465CC0; the port uploads all entries at once.
    // Sprites / scripts come from the LogicView, THTX pixels from its PresentView: core keeps no pixels,
    // the recorder gets them with the create command and `TexSource::Anm { file, entry }` as provenance.
    pub fn load(
        &mut self,
        rec: &mut Recorder,
        archive: &LogicView,
        slot: usize,
        name: &str,
    ) -> Result<()> {
        ensure!(slot < SLOTS, "anm slot {slot} out of range");
        let chunks = parse(&archive.read(name)?)?;
        // Decoded before the unload so a bad THTX still fails the load with the slot untouched.
        let mut pixels = textures(&archive.present().read(name)?)?;
        ensure!(
            pixels.len() == chunks.len(),
            "{name}: presentation entries differ"
        );
        self.unload(rec, slot);
        let mut entry = 0;
        self.insert(slot, name, chunks, |c| {
            let id = match pixels[entry as usize].take() {
                Some(t) => rec.create_anm_texture(name, entry, t.width, t.height, &t.rgba),
                // '@' entries are blank render targets (text / capture).
                None => rec.create_anm_texture(
                    name,
                    entry,
                    c.width.max(1),
                    c.height.max(1),
                    &vec![0; (c.width.max(1) * c.height.max(1) * 4) as usize],
                ),
            };
            rec.set_label(id, &format!("{name}#{entry}"), c.width, c.height);
            entry += 1;
            id
        });
        self.entries_loaded += entry;
        Ok(())
    }

    // Concatenates every entry's sprites and scripts into the slot's cumulative arrays.
    pub fn insert(
        &mut self,
        slot: usize,
        name: &str,
        chunks: Vec<Chunk>,
        mut make_tex: impl FnMut(&Chunk) -> TexId,
    ) {
        let (mut sprites, mut scripts, mut textures) = (Vec::new(), Vec::new(), Vec::new());
        for c in chunks {
            let tex = make_tex(&c);
            textures.push(tex);
            let (tw, th) = (c.width.max(1) as f32, c.height.max(1) as f32);
            sprites.extend(c.sprites.iter().map(|s| SpriteData {
                tex,
                // Normalised by the header's logical size, not the THTX size (03 §2.2).
                uv: [s.x / tw, s.y / th, (s.x + s.w) / tw, (s.y + s.h) / th],
                w: s.w,
                h: s.h,
            }));
            scripts.extend(c.scripts.into_iter().map(Arc::new));
        }
        self.slots[slot] = Some(AnmLoaded {
            name: name.to_string(),
            sprites,
            scripts,
            textures,
        });
    }

    pub fn unload(&mut self, rec: &mut Recorder, slot: usize) {
        if let Some(a) = self.slots.get_mut(slot).and_then(Option::take) {
            a.textures.into_iter().for_each(|t| rec.free_texture(t));
        }
    }

    pub fn get(&self, slot: usize) -> Option<&AnmLoaded> {
        self.slots.get(slot)?.as_ref()
    }

    pub fn sprite(&self, slot: usize, index: usize) -> Option<&SpriteData> {
        self.get(slot)?.sprites.get(index)
    }

    pub fn script(&self, slot: usize, index: usize) -> Option<&Script> {
        self.get(slot)?.scripts.get(index).map(|s| &**s)
    }

    pub fn script_mut(&mut self, slot: usize, index: usize) -> Option<&mut Script> {
        self.slots
            .get_mut(slot)?
            .as_mut()?
            .scripts
            .get_mut(index)
            .map(Arc::make_mut)
    }

    // Statistics counter (05 §4).
    pub fn begin_frame(&mut self) {
        self.vm_counter = 0;
    }

    // AnmLoaded::StartScriptAtOrigin 0x40B910: pos and pos_offset are zeroed before the frame-0 run.
    pub fn set_script(
        &mut self,
        rng: &mut crate::rng::Rng,
        vm: &mut Sprite,
        slot: usize,
        index: usize,
    ) {
        vm.script_index = lo16_index(index);
        vm.pos = [0.0; 3];
        vm.pos_offset = [0.0; 3];
        self.start_script(rng, vm, slot, index);
    }

    // AnmLoaded::StartScript 0x4069F0 (09 §4.5): like `set_script` but keeps the VM pos / pos offset.
    pub fn file_set_script(
        &mut self,
        rng: &mut crate::rng::Rng,
        vm: &mut Sprite,
        slot: usize,
        index: usize,
    ) {
        vm.script_index = lo16_index(index);
        self.start_script(rng, vm, slot, index);
    }

    // AnmLoaded::SetScript 0x45E580: a missing script zeroes the whole VM; otherwise init and run once (frame 0).
    pub fn start_script(
        &mut self,
        rng: &mut crate::rng::Rng,
        vm: &mut Sprite,
        slot: usize,
        index: usize,
    ) {
        if self.script(slot, index).is_none() {
            *vm = Sprite {
                script_index: 0,
                ..Sprite::default()
            };
            return;
        }
        vm.init();
        vm.anm_slot = lo16_index(slot);
        vm.remove(VmFlags::FLIP_X | VmFlags::FLIP_Y | VmFlags::VISIBLE);
        vm.script = Some((slot, index));
        vm.ip = Some(AnmOff(0));
        vm.time.set(0);
        vm.run(self, rng);
    }

    // The VM write of a draw (draw-phase step): DrawByMode mode 5 and Draw3DWorld rebuild the cached world matrix
    // behind the same visibility / sprite guards; every other mode writes nothing.
    pub fn prepare(&self, vm: &mut Sprite, mode: i32) {
        if mode == 5 && self.drawable(vm).is_some() {
            Self::update_world_matrix(vm);
        }
    }

    // Visible, enabled, primary alpha ≠ 0, has a sprite, and the sprite exists.
    pub(crate) fn drawable(&self, vm: &Sprite) -> Option<SpriteData> {
        use spriteengine::*;
        if !vm.vm_flags().contains(VmFlags::VISIBLE | VmFlags::ENABLED)
            || vm.color[A] == 0
            || !vm.has_sprite
        {
            return None;
        }
        self.sprite(
            table_index(i32::from(vm.anm_slot)),
            table_index(i32::from(vm.sprite_index)),
        )
        .copied()
    }

    // Mode-5 world matrix: base (w/256, h/256) × scale, then × RotX × RotY × RotZ (each only if ≠ 0).
    fn update_world_matrix(vm: &mut Sprite) {
        use spriteengine::*;
        if vm.has(VmFlags::ROT_DIRTY | VmFlags::SCALE_DIRTY) && !vm.has(VmFlags::FREEZE_MATRIX) {
            let mut m = Mat4::scale(
                vm.sprite_w / 256.0 * vm.scale[0],
                vm.sprite_h / 256.0 * vm.scale[1],
                1.0,
            );
            let [rx, ry, rz] = vm.rotation;
            if rx != 0.0 {
                m = m.mul(&Mat4::rotation_x(rx));
            }
            if ry != 0.0 {
                m = m.mul(&Mat4::rotation_y(ry));
            }
            if rz != 0.0 {
                m = m.mul(&Mat4::rotation_z(rz));
            }
            vm.world_matrix = m;
            vm.remove(VmFlags::ROT_DIRTY | VmFlags::SCALE_DIRTY);
        }
    }

    // SpriteEngine::ResetColorModulation 0x40BAB0 (06 §10.2): +4 := 0, colour 0x80808080.
    pub fn tint_off(&mut self) {
        (self.tint, self.tint_on) = (0x8080_8080, false);
    }

    // Stage::SetTintColor 0x409160 (06 §10.2 step 3): a second request in the same frame averages each channel.
    pub fn request_tint(&mut self, c: u32) {
        self.stage_tint = Some(match self.stage_tint {
            Some(o) => {
                let (a, b) = (o.to_le_bytes(), c.to_le_bytes());
                u32::from_le_bytes(std::array::from_fn(|k| {
                    ((u32::from(a[k]) + u32::from(b[k])) / 2) as u8
                }))
            }
            None => c,
        });
    }

    // Global tint: D3DCOLOR at SpriteEngine+0, enabled by +4; every channel including alpha.
    pub fn tinted(&self, rgba: [u8; 4]) -> [u8; 4] {
        match self.tint_state() {
            Some(t) => t.rgba(rgba),
            None => rgba,
        }
    }

    // The global tint +0 while +4 is on, else None.
    pub fn tint_state(&self) -> Option<Tint> {
        self.tint_on.then_some(Tint(self.tint))
    }
}

// D3DXVec3Length: the projected difference includes the depth (13 §2.6c).
pub fn length3(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

// ANM container (03 §2–§4) and script instruction decoder (05 §1, §5).

#[derive(Debug, thiserror::Error)]
pub enum AnmError {
    #[error("bad THTX magic")]
    BadThtxMagic,
    #[error("unknown THTX format {0}")]
    UnknownThtxFormat(u16),
    #[error("anm version mismatch")]
    VersionMismatch,
}

pub type AnmResult<T> = std::result::Result<T, AnmError>;

// AnmSprite record, 20 bytes at entry_start + sprite_offset; x, y, w, h in logical texture pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnmSprite {
    // Always the file-wide cumulative sprite index; the loader ignores it.
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

// One script of the entry's script table; scripts are addressed by cumulative index.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    // Ignored by the original loader.
    pub id: i32,
    // Instruction bytes up to the next script (scripts are contiguous).
    pub data: Vec<u8>,
}

// Embedded THTX texture block, decoded to RGBA8.
pub struct Thtx {
    pub format: u16,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

// One texture entry of the chain, logic data only; its pixels are `textures(..)[entry]`.
pub struct Chunk {
    // Image name at +0x1C; a leading '@' means a blank render-target texture.
    pub name: String,
    // Logical size at +0x0C/+0x10: sprite UVs are normalised by it, not by the THTX size.
    pub width: u32,
    pub height: u32,
    pub sprites: Vec<AnmSprite>,
    pub scripts: Vec<Script>,
    // THTX offset +0x30 is non-zero: the pixels come from `textures`, not from this logic record.
    pub has_texture: bool,
}

fn u32at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn f32at(b: &[u8], o: usize) -> f32 {
    f32::from_bits(u32at(b, o))
}

fn u16at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

// THTX header: magic, u16 0, u16 format, u16 width, u16 height, u32 size, then packed rows at +0x10.
pub fn decode_thtx(b: &[u8]) -> AnmResult<Thtx> {
    if b.len() < 16 || &b[0..4] != b"THTX" {
        return Err(AnmError::BadThtxMagic);
    }
    let format = u16at(b, 6);
    let (width, height) = (u32::from(u16at(b, 8)), u32::from(u16at(b, 10)));
    let px = &b[16..];
    let n = (width * height) as usize;
    let mut rgba = Vec::with_capacity(n * 4);
    // 5/6-bit channels widened to 8 bits by bit replication for the RGBA8 upload (03 §3 allows full precision).
    let x5 = |v: u16| ((v << 3) | (v >> 2)) as u8;
    let x6 = |v: u16| ((v << 2) | (v >> 4)) as u8;
    match format {
        // Formats: 1 A8R8G8B8, 2 A1R5G5B5, 3 R5G6B5, 4 R8G8B8, 5 A4R4G4B4 (little-endian words).
        1 => {
            for p in px[..n * 4].as_chunks::<4>().0 {
                rgba.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        2 => {
            for &p in px[..n * 2].as_chunks::<2>().0 {
                let v = u16::from_le_bytes(p);
                rgba.extend([
                    x5((v >> 10) & 31),
                    x5((v >> 5) & 31),
                    x5(v & 31),
                    if v & 0x8000 != 0 { 255 } else { 0 },
                ]);
            }
        }
        3 => {
            for &p in px[..n * 2].as_chunks::<2>().0 {
                let v = u16::from_le_bytes(p);
                rgba.extend([x5(v >> 11), x6((v >> 5) & 63), x5(v & 31), 255]);
            }
        }
        4 => {
            for p in px[..n * 3].as_chunks::<3>().0 {
                rgba.extend([p[2], p[1], p[0], 255]);
            }
        }
        5 => {
            for &p in px[..n * 2].as_chunks::<2>().0 {
                let v = u16::from_le_bytes(p);
                let n4 = |s: u16| (((v >> s) & 15) * 17) as u8;
                rgba.extend([n4(8), n4(4), n4(0), n4(12)]);
            }
        }
        f => return Err(AnmError::UnknownThtxFormat(f)),
    }
    Ok(Thtx {
        format,
        width,
        height,
        rgba,
    })
}

// SpriteEngine::PreloadAnmFile 0x465860: entry k+1 at entry_k + next_offset (+0x38), 0 ends the chain; yields each entry's
// file offset. Version must be 3, otherwise the load fails.
fn entries(b: &[u8]) -> AnmResult<Vec<usize>> {
    let mut v = Vec::new();
    let mut base = 0;
    loop {
        let c = &b[base..];
        if u32at(c, 0x28) != 3 {
            return Err(AnmError::VersionMismatch);
        }
        v.push(base);
        match u32at(c, 0x38) as usize {
            0 => return Ok(v),
            next => base += next,
        }
    }
}

// Logic half of SpriteEngine::PreloadAnmFile 0x465860: entries, sprites, scripts; no pixels are touched.
pub fn parse(b: &[u8]) -> AnmResult<Vec<Chunk>> {
    entries(b)?.into_iter().map(|base| entry(b, base)).collect()
}

fn entry(b: &[u8], base: usize) -> AnmResult<Chunk> {
    let c = &b[base..];
    let (n_spr, n_scr) = (u32at(c, 0) as usize, u32at(c, 4) as usize);
    let (width, height) = (u32at(c, 0x0c), u32at(c, 0x10));
    let name_off = u32at(c, 0x1c) as usize;
    let thtx_off = u32at(c, 0x30) as usize;
    let next = u32at(c, 0x38) as usize;
    let name_end = c[name_off..].iter().position(|&x| x == 0).unwrap_or(0);
    let name = String::from_utf8_lossy(&c[name_off..name_off + name_end]).into_owned();
    let sprites = (0..n_spr)
        .map(|i| {
            let o = u32at(c, 0x40 + 4 * i) as usize;
            AnmSprite {
                id: u32at(c, o),
                x: f32at(c, o + 4),
                y: f32at(c, o + 8),
                w: f32at(c, o + 12),
                h: f32at(c, o + 16),
            }
        })
        .collect();
    // Script table {i32 id, u32 offset}[script_count] follows the sprite offsets.
    let tbl = 0x40 + 4 * n_spr;
    let offs: Vec<(i32, usize)> = (0..n_scr)
        .map(|i| {
            (
                u32at(c, tbl + 8 * i).cast_signed(),
                u32at(c, tbl + 8 * i + 4) as usize,
            )
        })
        .collect();
    // Script length is not stored: each script ends at the next script start, the THTX block or the next entry.
    let limit = if thtx_off != 0 {
        thtx_off
    } else if next != 0 {
        next
    } else {
        c.len()
    };
    let mut sorted: Vec<usize> = offs.iter().map(|o| o.1).collect();
    sorted.sort();
    let scripts = offs
        .into_iter()
        .map(|(id, o)| {
            let end = sorted
                .iter()
                .copied()
                .find(|&e| e > o)
                .unwrap_or(limit)
                .min(limit);
            Script {
                id,
                data: c[o..end].to_vec(),
            }
        })
        .collect();
    Ok(Chunk {
        name,
        width,
        height,
        sprites,
        scripts,
        has_texture: thtx_off != 0,
    })
}

// Pixel half of SpriteEngine::PreloadAnmFile / SpriteEngine::LoadAnmSprites 0x465CC0: one decoded THTX per entry, `None` for
// entries without a THTX block ('@' render targets). Same entry order as `parse`.
pub fn textures(b: &[u8]) -> AnmResult<Vec<Option<Thtx>>> {
    entries(b)?
        .into_iter()
        .map(|base| match u32at(b, base + 0x30) as usize {
            0 => Ok(None),
            off => decode_thtx(&b[base + off..]).map(Some),
        })
        .collect()
}

// Byte offset from the script start (jump / branch targets and the VM ip are script-relative).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnmOff(pub u32);

impl AnmOff {
    pub const fn at(self) -> usize {
        self.0 as usize
    }

    // `self + n` bytes; script offsets stay far below 2^32 (scripts are a few KiB).
    #[must_use]
    pub const fn add(self, n: usize) -> Self {
        Self(self.0.wrapping_add(n as u32))
    }
}

// Instruction header at `off`: i16 op, u16 size (header + args), i16 time, u16 var mask; args at off + 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ins {
    pub off: AnmOff,
    pub op: i16,
    pub size: u16,
    pub time: i16,
    pub mask: u16,
}

// One 4-byte argument (05 §3): the raw bits and its var-mask bit (set = the bits are a variable id).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arg {
    pub raw: u32,
    pub var: bool,
}

impl Ins {
    // Header at `off`; `None` when the header or one of the (at most 8) args its size covers lies past the end.
    pub fn read(d: &[u8], off: AnmOff) -> Option<Ins> {
        let ip = off.at();
        let h = d.get(ip..ip.checked_add(8)?)?;
        let ins = Ins {
            off,
            op: i16::from_le_bytes([h[0], h[1]]),
            size: u16::from_le_bytes([h[2], h[3]]),
            time: i16::from_le_bytes([h[4], h[5]]),
            mask: u16::from_le_bytes([h[6], h[7]]),
        };
        d.get(ip + 8..ip + 8 + 4 * ins.nargs())?;
        Some(ins)
    }

    // Args the size covers, capped at 8 (the VM's argument buffer).
    pub fn nargs(&self) -> usize {
        (usize::from(self.size).saturating_sub(8) / 4).min(8)
    }

    // Raw bits of arg k; 0 for an arg the size does not cover.
    pub fn raw(&self, d: &[u8], k: usize) -> u32 {
        if k >= self.nargs() {
            return 0;
        }
        let o = self.off.at() + 8 + 4 * k;
        u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
    }

    pub fn arg(&self, d: &[u8], k: usize) -> Arg {
        Arg {
            raw: self.raw(d, k),
            var: self.mask & (1 << k) != 0,
        }
    }
}

// Arg letters of the 05 §5 opcode table: i int, f float, V int var dest, W float var dest, O offset, T time.
pub fn signature(op: i16) -> Option<&'static str> {
    Some(match op {
        -1 | 0 | 1 | 2 | 10 | 11 | 20 | 22 | 23 | 89 => "",
        3 | 8 | 16 | 21 | 24 | 25 | 28 | 30 | 31 | 79 | 82 | 83 | 85 | 88 => "i",
        4 => "OT",
        5 => "VOT",
        6 | 12 | 13 => "fff",
        7 | 14 => "ff",
        9 | 34 | 84 | 87 => "iii",
        15 => "ii",
        17..=19 => "fffi",
        26 | 27 | 80 | 81 => "f",
        29 => "ffi",
        32 | 35 => "iifff",
        33 | 86 => "iiiii",
        36 => "iiff",
        // Ops 37–58: odd int, even float; 49–58 take two sources.
        37..=58 => match (op % 2 == 1, op >= 49) {
            (true, false) => "Vi",
            (false, false) => "Wf",
            (true, true) => "Vii",
            (false, true) => "Wff",
        },
        59 => "Vi",
        60..=65 => "Wf",
        66 => "W",
        67..=78 => {
            if op % 2 == 1 {
                "iiOT"
            } else {
                "ffOT"
            }
        }
        _ => return None,
    })
}

// Control flow, waits and interrupts (05 §4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlowOp {
    // Op −1 end, op 1 hide_stop: visible = 0, script finished.
    End,
    // Op 2 stop: finished, visible kept.
    Stop,
    // Op 0 nop; op 21 interrupt label (a no-op when executed).
    Nop,
    Jump {
        to: Arg,
        time: Arg,
    },
    LoopDec {
        var: Arg,
        to: Arg,
        time: Arg,
    },
    // Ops 20 / 23 (`hide` = 23).
    WaitInterrupt {
        hide: bool,
    },
    // Ops 67–78: odd int, even float compare.
    Branch {
        cmp: Cmp,
        float: bool,
        a: Arg,
        b: Arg,
        to: Arg,
        time: Arg,
    },
    Wait(Arg),
    ReturnInterrupt,
}

// Compare of ops 67–78 in table order (op − 67) / 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

// Direct state writes: sprite, transform, colour, flag bits, UV, blend, draw mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpriteOp {
    Sprite(Arg),
    Pos([Arg; 3]),
    Scale([Arg; 2]),
    // Op 8 alpha / op 85 alpha2 (`second`).
    Alpha { second: bool, a: Arg },
    // Op 9 colour / op 84 colour2.
    Color { second: bool, rgb: [Arg; 3] },
    FlipX,
    FlipY,
    Rotation([Arg; 3]),
    AngularVel([Arg; 3]),
    ScaleGrowth([Arg; 2]),
    BlendAdditive(Arg),
    AnchorTopLeft,
    PosTargetOffset(Arg),
    SetTag(Arg),
    // Ops 26 / 27: axis 0 u, 1 v.
    UvAdd { axis: usize, d: Arg },
    Visible(Arg),
    ZwriteOff(Arg),
    StageCamera(Arg),
    // Ops 80 / 81.
    UvScroll { axis: usize, s: Arg },
    BlendMode(Arg),
    // Op 83 reads its arg raw, no variable support.
    DrawMode(u32),
    UseColor2(Arg),
}

// Interpolation slot starts (ops 15, 17–19, 29, 32–36, 86, 87).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InterpOp {
    AlphaFade {
        a: Arg,
        dur: Arg,
    },
    // Ops 17 / 18 / 19 = easing modes 0 / 4 / 6.
    PosFixed {
        mode: i32,
        end: [Arg; 3],
        dur: Arg,
    },
    ScaleLinear {
        end: [Arg; 2],
        dur: Arg,
    },
    Pos {
        dur: Arg,
        mode: Arg,
        end: [Arg; 3],
    },
    // Op 33 colour / op 86 colour2.
    Color {
        second: bool,
        dur: Arg,
        mode: Arg,
        rgb: [Arg; 3],
    },
    // Op 34 alpha / op 87 alpha2.
    Alpha {
        second: bool,
        dur: Arg,
        mode: Arg,
        a: Arg,
    },
    Rotation {
        dur: Arg,
        mode: Arg,
        end: [Arg; 3],
    },
    Scale {
        dur: Arg,
        mode: Arg,
        end: [Arg; 2],
    },
}

// Variable arithmetic of ops 37–58 in table order (op − 37) / 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arith {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Add3,
    Sub3,
    Mul3,
    Div3,
    Rem3,
}

// Ops 61–65.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathFn {
    Sin,
    Cos,
    Tan,
    Acos,
    Atan,
}

// Variable ops 37–66 (05 §3); `dst` is always arg 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VarOp {
    // Odd ops 37–57 int (`float` false), even 38–58 float.
    Arith {
        f: Arith,
        float: bool,
        dst: Arg,
        b: Arg,
        c: Arg,
    },
    IRand {
        dst: Arg,
        n: Arg,
    },
    FRand {
        dst: Arg,
        x: Arg,
    },
    Math {
        f: MathFn,
        dst: Arg,
        x: Arg,
    },
    NormAngle {
        dst: Arg,
    },
}

// One decoded instruction of the opcode table, grouped as the VM executes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Flow(FlowOp),
    Sprite(SpriteOp),
    Interp(InterpOp),
    Var(VarOp),
    // Not in the table; every data opcode is known (05 §11).
    Unknown(i16),
}

const CMPS: [Cmp; 6] = [Cmp::Eq, Cmp::Ne, Cmp::Lt, Cmp::Le, Cmp::Gt, Cmp::Ge];
const ARITH: [Arith; 11] = [
    Arith::Set,
    Arith::Add,
    Arith::Sub,
    Arith::Mul,
    Arith::Div,
    Arith::Rem,
    Arith::Add3,
    Arith::Sub3,
    Arith::Mul3,
    Arith::Div3,
    Arith::Rem3,
];
const MATH: [MathFn; 5] = [
    MathFn::Sin,
    MathFn::Cos,
    MathFn::Tan,
    MathFn::Acos,
    MathFn::Atan,
];

// Table index of an op inside its range (`op - first`, step `step`); only called with op in that range.
fn rank(op: i16, first: i16, step: i16) -> usize {
    usize::from((op - first).cast_unsigned()) / usize::from(step.cast_unsigned())
}

impl Op {
    // Decode `ins` from the script bytes it was read from; args past the size read as 0.
    pub fn decode(ins: &Ins, d: &[u8]) -> Op {
        let a = |k: usize| ins.arg(d, k);
        let a2 = |k: usize| [a(k), a(k + 1)];
        let a3 = |k: usize| [a(k), a(k + 1), a(k + 2)];
        let op = ins.op;
        let flow = |f| Op::Flow(f);
        let spr = |s| Op::Sprite(s);
        let interp = |i| Op::Interp(i);
        match op {
            -1 | 1 => flow(FlowOp::End),
            2 => flow(FlowOp::Stop),
            0 | 21 => flow(FlowOp::Nop),
            4 => flow(FlowOp::Jump {
                to: a(0),
                time: a(1),
            }),
            5 => flow(FlowOp::LoopDec {
                var: a(0),
                to: a(1),
                time: a(2),
            }),
            20 | 23 => flow(FlowOp::WaitInterrupt { hide: op == 23 }),
            67..=78 => flow(FlowOp::Branch {
                cmp: CMPS[rank(op, 67, 2)],
                float: op % 2 == 0,
                a: a(0),
                b: a(1),
                to: a(2),
                time: a(3),
            }),
            79 => flow(FlowOp::Wait(a(0))),
            89 => flow(FlowOp::ReturnInterrupt),
            3 => spr(SpriteOp::Sprite(a(0))),
            6 => spr(SpriteOp::Pos(a3(0))),
            7 => spr(SpriteOp::Scale(a2(0))),
            8 | 85 => spr(SpriteOp::Alpha {
                second: op == 85,
                a: a(0),
            }),
            9 | 84 => spr(SpriteOp::Color {
                second: op == 84,
                rgb: a3(0),
            }),
            10 => spr(SpriteOp::FlipX),
            11 => spr(SpriteOp::FlipY),
            12 => spr(SpriteOp::Rotation(a3(0))),
            13 => spr(SpriteOp::AngularVel(a3(0))),
            14 => spr(SpriteOp::ScaleGrowth(a2(0))),
            16 => spr(SpriteOp::BlendAdditive(a(0))),
            22 => spr(SpriteOp::AnchorTopLeft),
            24 => spr(SpriteOp::PosTargetOffset(a(0))),
            25 => spr(SpriteOp::SetTag(a(0))),
            26 | 27 => spr(SpriteOp::UvAdd {
                axis: rank(op, 26, 1),
                d: a(0),
            }),
            28 => spr(SpriteOp::Visible(a(0))),
            30 => spr(SpriteOp::ZwriteOff(a(0))),
            31 => spr(SpriteOp::StageCamera(a(0))),
            80 | 81 => spr(SpriteOp::UvScroll {
                axis: rank(op, 80, 1),
                s: a(0),
            }),
            82 => spr(SpriteOp::BlendMode(a(0))),
            83 => spr(SpriteOp::DrawMode(a(0).raw)),
            88 => spr(SpriteOp::UseColor2(a(0))),
            15 => interp(InterpOp::AlphaFade { a: a(0), dur: a(1) }),
            17..=19 => interp(InterpOp::PosFixed {
                mode: [0, 4, 6][rank(op, 17, 1)],
                end: a3(0),
                dur: a(3),
            }),
            29 => interp(InterpOp::ScaleLinear {
                end: a2(0),
                dur: a(2),
            }),
            32 => interp(InterpOp::Pos {
                dur: a(0),
                mode: a(1),
                end: a3(2),
            }),
            33 | 86 => interp(InterpOp::Color {
                second: op == 86,
                dur: a(0),
                mode: a(1),
                rgb: a3(2),
            }),
            34 | 87 => interp(InterpOp::Alpha {
                second: op == 87,
                dur: a(0),
                mode: a(1),
                a: a(2),
            }),
            35 => interp(InterpOp::Rotation {
                dur: a(0),
                mode: a(1),
                end: a3(2),
            }),
            36 => interp(InterpOp::Scale {
                dur: a(0),
                mode: a(1),
                end: a2(2),
            }),
            37..=58 => Op::Var(VarOp::Arith {
                f: ARITH[rank(op, 37, 2)],
                float: op % 2 == 0,
                dst: a(0),
                b: a(1),
                c: a(2),
            }),
            59 => Op::Var(VarOp::IRand { dst: a(0), n: a(1) }),
            60 => Op::Var(VarOp::FRand { dst: a(0), x: a(1) }),
            61..=65 => Op::Var(VarOp::Math {
                f: MATH[rank(op, 61, 1)],
                dst: a(0),
                x: a(1),
            }),
            66 => Op::Var(VarOp::NormAngle { dst: a(0) }),
            _ => Op::Unknown(op),
        }
    }
}

// Standalone .jpg / .png image size from the file header (03 §1); pixels are decoded by the renderer.

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImgError {
    #[error("not a png or jpeg image")]
    Format,
    #[error("image header truncated")]
    Truncated,
}

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

fn be16(b: &[u8], at: usize) -> Result<u16, ImgError> {
    b.get(at..at + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
        .ok_or(ImgError::Truncated)
}

fn be32(b: &[u8], at: usize) -> Result<u32, ImgError> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(ImgError::Truncated)
}

// PNG: signature, then the IHDR chunk (length, "IHDR", width, height; big-endian).
fn png_dims(b: &[u8]) -> Result<(u32, u32), ImgError> {
    if b.get(12..16) != Some(b"IHDR") {
        return Err(ImgError::Truncated);
    }
    Ok((be32(b, 16)?, be32(b, 20)?))
}

// JPEG: walk marker segments after SOI to the first SOFn frame header (precision, height, width; big-endian).
fn jpeg_dims(b: &[u8]) -> Result<(u32, u32), ImgError> {
    let mut at = 2;
    loop {
        if *b.get(at).ok_or(ImgError::Truncated)? != 0xFF {
            return Err(ImgError::Format);
        }
        let m = *b.get(at + 1).ok_or(ImgError::Truncated)?;
        match m {
            // Fill byte before a marker.
            0xFF => at += 1,
            // Standalone markers without a length: TEM, RSTn.
            0x01 | 0xD0..=0xD7 => at += 2,
            // SOF0–SOF15 except DHT (C4), JPG (C8), DAC (CC).
            0xC0..=0xCF if !matches!(m, 0xC4 | 0xC8 | 0xCC) => {
                let h = be16(b, at + 5)?;
                let w = be16(b, at + 7)?;
                return Ok((u32::from(w), u32::from(h)));
            }
            0xD9 | 0xDA => return Err(ImgError::Format),
            _ => at += 2 + usize::from(be16(b, at + 2)?),
        }
    }
}

/// Width and height of a .png or .jpg file, read from its header only.
pub fn dims(bytes: &[u8]) -> Result<(u32, u32), ImgError> {
    if bytes.starts_with(&PNG_MAGIC) {
        png_dims(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg_dims(bytes)
    } else {
        Err(ImgError::Format)
    }
}

#[cfg(test)]
mod img_tests {
    use super::*;

    #[test]
    fn png_header() {
        let mut b = PNG_MAGIC.to_vec();
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&640u32.to_be_bytes());
        b.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(dims(&b), Ok((640, 480)));
        assert_eq!(dims(&b[..20]), Err(ImgError::Truncated));
    }

    #[test]
    fn jpeg_header() {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x4A, 0x46];
        b.extend_from_slice(&[0xFF, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01, 0xE0, 0x02, 0x80]);
        assert_eq!(dims(&b), Ok((640, 480)));
        assert_eq!(dims(&[0xFF, 0xD8, 0xFF, 0xD9]), Err(ImgError::Format));
        assert_eq!(dims(b"GIF89a"), Err(ImgError::Format));
    }

    // Every .jpg / .png of th08.dat (37 + 2): header size equals the decoded image's size.
    #[test]
    fn vanilla_images_match_decoder() {
        let Some(ar) = crate::core::testdata::archive() else {
            return;
        };
        let mut n = 0;
        for name in ar
            .names()
            .iter()
            .filter(|n| n.ends_with(".jpg") || n.ends_with(".png"))
        {
            let b = ar.read(name).unwrap();
            let img = image::load_from_memory(&b).unwrap();
            assert_eq!(dims(&b), Ok((img.width(), img.height())), "{name}");
            n += 1;
        }
        assert_eq!(n, 39);
    }
}
#[cfg(test)]
mod anm_tests {
    use super::*;

    type LegacyEntry = (String, u32, u32, Vec<AnmSprite>, Vec<Script>, Option<Thtx>);

    // Single-pass reference parser (sprites, scripts and decoded THTX together) for the split test.
    fn legacy(b: &[u8]) -> Vec<LegacyEntry> {
        let mut out = Vec::new();
        let mut base = 0;
        loop {
            let c = &b[base..];
            let (n_spr, n_scr) = (u32at(c, 0) as usize, u32at(c, 4) as usize);
            assert_eq!(u32at(c, 0x28), 3);
            let (thtx_off, next) = (u32at(c, 0x30) as usize, u32at(c, 0x38) as usize);
            let name_off = u32at(c, 0x1c) as usize;
            let name_end = c[name_off..].iter().position(|&x| x == 0).unwrap_or(0);
            let name = String::from_utf8_lossy(&c[name_off..name_off + name_end]).into_owned();
            let sprites = (0..n_spr)
                .map(|i| {
                    let o = u32at(c, 0x40 + 4 * i) as usize;
                    let f = |k| f32at(c, o + k);
                    AnmSprite {
                        id: u32at(c, o),
                        x: f(4),
                        y: f(8),
                        w: f(12),
                        h: f(16),
                    }
                })
                .collect();
            let tbl = 0x40 + 4 * n_spr;
            let offs: Vec<(i32, usize)> = (0..n_scr)
                .map(|i| {
                    (
                        u32at(c, tbl + 8 * i).cast_signed(),
                        u32at(c, tbl + 8 * i + 4) as usize,
                    )
                })
                .collect();
            let limit = [thtx_off, next, c.len()]
                .into_iter()
                .find(|&x| x != 0)
                .unwrap();
            let mut sorted: Vec<usize> = offs.iter().map(|o| o.1).collect();
            sorted.sort();
            let scripts = offs
                .into_iter()
                .map(|(id, o)| {
                    let end = sorted
                        .iter()
                        .copied()
                        .find(|&e| e > o)
                        .unwrap_or(limit)
                        .min(limit);
                    Script {
                        id,
                        data: c[o..end].to_vec(),
                    }
                })
                .collect();
            let tex = (thtx_off != 0).then(|| decode_thtx(&c[thtx_off..]).unwrap());
            out.push((name, u32at(c, 0x0c), u32at(c, 0x10), sprites, scripts, tex));
            if next == 0 {
                return out;
            }
            base += next;
        }
    }

    // The logic / pixel split yields the same sprites, scripts and pixel bytes as the single-pass parser, every file.
    #[test]
    fn split_matches_legacy() {
        let Some(ar) = crate::core::testdata::archive() else {
            return;
        };
        let (mut files, mut tex) = (0, 0);
        for n in ar.names().iter().filter(|n| n.ends_with(".anm")) {
            let b = ar.read(n).unwrap();
            let chunks = parse(&b).unwrap_or_else(|e| panic!("{n}: {e}"));
            let pixels = textures(&b).unwrap_or_else(|e| panic!("{n}: {e}"));
            let old = legacy(&b);
            assert_eq!((chunks.len(), pixels.len()), (old.len(), old.len()), "{n}");
            for ((c, p), (name, w, h, spr, scr, t)) in chunks.iter().zip(&pixels).zip(&old) {
                assert_eq!((&c.name, c.width, c.height), (name, *w, *h), "{n}");
                let bits = |v: &[AnmSprite]| -> Vec<[u32; 5]> {
                    v.iter()
                        .map(|s| {
                            [
                                s.id,
                                s.x.to_bits(),
                                s.y.to_bits(),
                                s.w.to_bits(),
                                s.h.to_bits(),
                            ]
                        })
                        .collect()
                };
                assert_eq!(bits(&c.sprites), bits(spr), "{n}");
                assert_eq!(&c.scripts, scr, "{n}");
                assert_eq!(c.has_texture, t.is_some(), "{n}");
                let key = |t: &Option<Thtx>| {
                    t.as_ref()
                        .map(|t| (t.format, t.width, t.height, t.rgba.clone()))
                };
                assert!(key(p) == key(t), "{n}: pixels differ");
            }
            tex += pixels.iter().filter(|t| t.is_some()).count();
            files += 1;
        }
        assert_eq!(files, 113);
        assert_eq!(tex, 306);
    }

    // Every op of the opcode table decodes to a known `Op`, every other number to `Unknown`.
    #[test]
    fn decode_covers_signature_table() {
        for op in i16::MIN..=i16::MAX {
            let mut b = Vec::from(op.to_le_bytes());
            b.extend(40u16.to_le_bytes());
            b.extend([0; 4 + 32]);
            let ins = Ins::read(&b, AnmOff(0)).unwrap();
            let known = !matches!(Op::decode(&ins, &b), Op::Unknown(_));
            assert_eq!(known, signature(op).is_some(), "op {op}");
        }
    }

    // Decoding every instruction of every vanilla script: no `Unknown`, sizes match the signature, args by mask.
    #[test]
    fn decode_vanilla_scripts() {
        let Some(ar) = crate::core::testdata::archive() else {
            return;
        };
        let mut n_ins = 0;
        for n in ar.names().iter().filter(|n| n.ends_with(".anm")) {
            for c in parse(&ar.read(n).unwrap()).unwrap() {
                for s in &c.scripts {
                    let mut ip = AnmOff(0);
                    while let Some(i) = Ins::read(&s.data, ip) {
                        let op = Op::decode(&i, &s.data);
                        assert!(!matches!(op, Op::Unknown(_)), "{n}: op {}", i.op);
                        let sig = signature(i.op).unwrap();
                        assert_eq!(i.nargs(), sig.len(), "{n}: op {}", i.op);
                        n_ins += 1;
                        if i.op == -1 {
                            break;
                        }
                        ip = ip.add(usize::from(i.size));
                    }
                }
            }
        }
        assert_eq!(n_ins, 17_117);
    }

    // Truncated args: the header alone is not enough when the size covers args past the end.
    #[test]
    fn read_needs_covered_args() {
        let mut b = Vec::from(3i16.to_le_bytes());
        b.extend(12u16.to_le_bytes());
        b.extend([0; 4]);
        assert!(Ins::read(&b, AnmOff(0)).is_none());
        b.extend(7u32.to_le_bytes());
        let i = Ins::read(&b, AnmOff(0)).unwrap();
        assert_eq!((i.nargs(), i.raw(&b, 0), i.raw(&b, 1)), (1, 7, 0));
        assert_eq!(
            Op::decode(&i, &b),
            Op::Sprite(SpriteOp::Sprite(Arg { raw: 7, var: false }))
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    // SpriteEngine::clone mid-animation: both copies step to the same VM state, RNG and draws; a
    // literal-destination write (05 §3) copies the clone's script instead of writing into the shared one.
    #[test]
    fn clone_mid_animation_steps_identically() {
        fn ins(op: i16, time: i16, mask: u16, args: &[u32]) -> Vec<u8> {
            let mut v = Vec::new();
            v.extend(op.to_le_bytes());
            v.extend(((8 + 4 * args.len()) as u16).to_le_bytes());
            v.extend(time.to_le_bytes());
            v.extend(mask.to_le_bytes());
            args.iter().for_each(|a| v.extend(a.to_le_bytes()));
            v
        }
        fn step(
            anm: &mut SpriteEngine,
            vms: &mut [Sprite],
            rng: &mut crate::rng::Rng,
            frames: usize,
        ) -> String {
            let mut rec = Recorder::new();
            for _ in 0..frames {
                anm.begin_frame();
                for vm in vms.iter_mut() {
                    vm.run(anm, rng);
                    anm.prepare(vm, vm.draw_mode);
                    crate::core::emit::anm::emit(anm, &mut rec, vm);
                }
            }
            format!("{:?}\n{vms:?}\n{rng:?}", rec.draws)
        }
        let mut s = ins(3, 0, 0, &[0]);
        let body = s.len() as u32;
        s.extend(ins(39, 1, 0, &[0, 1]));
        s.extend(ins(59, 1, 1, &[10000, 100]));
        s.extend(ins(4, 2, 0, &[body, 1]));
        let synthetic = Chunk {
            name: "t".into(),
            width: 256,
            height: 256,
            sprites: vec![AnmSprite {
                id: 0,
                x: 0.0,
                y: 0.0,
                w: 32.0,
                h: 16.0,
            }],
            scripts: vec![Script { id: 0, data: s }],
            has_texture: false,
        };
        let mut files = vec![("t".to_string(), vec![synthetic])];
        if let Some(ar) = crate::core::testdata::archive() {
            for n in ar.names().iter().filter(|n| n.ends_with(".anm")).take(6) {
                files.push((
                    n.clone(),
                    parse(&ar.read(n).unwrap()).unwrap(),
                ));
            }
        }
        let mut anm = SpriteEngine::default();
        let mut rng = crate::rng::Rng::seeded(0x1234);
        let mut vms = Vec::new();
        for (slot, (name, chunks)) in files.into_iter().enumerate() {
            let n = chunks.iter().map(|c| c.scripts.len()).sum::<usize>();
            anm.insert(slot, &name, chunks, |_| crate::out::drawlist::TexId(slot as u32));
            for k in 0..n {
                let mut vm = Sprite::default();
                anm.set_script(&mut rng, &mut vm, slot, k);
                vms.push(vm);
            }
        }
        let start = anm.script(0, 0).unwrap().data.clone();
        step(&mut anm, &mut vms, &mut rng, 30);
        assert_ne!(anm.script(0, 0).unwrap().data, start);
        let (mut anm2, mut vms2, mut rng2) = (anm.clone(), vms.clone(), rng.clone());
        assert!(Arc::ptr_eq(
            &anm.get(0).unwrap().scripts[0],
            &anm2.get(0).unwrap().scripts[0]
        ));
        let a = step(&mut anm, &mut vms, &mut rng, 120);
        let b = step(&mut anm2, &mut vms2, &mut rng2, 120);
        assert!(rng.total > 30);
        assert_eq!(a, b);
        let (s1, s2) = (anm.get(0).unwrap(), anm2.get(0).unwrap());
        assert!(!Arc::ptr_eq(&s1.scripts[0], &s2.scripts[0]));
        assert_eq!(s1.scripts[0].data, s2.scripts[0].data);
    }
}
