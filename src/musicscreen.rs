#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Music room `MusicScreen::RegisterChain` 0x449254, scene 8 (16 §5.1–§5.3): musiccmt.txt list, heard flags, track selection, draw step.

use crate::spriteengine::{self, Sprite};
use crate::ascii::Text;
use crate::out::builtin::Builtin;
use crate::out::drawlist::{TexId, TextCmd};
use crate::app::Ctx;
use crate::unsorted::{BOMB, DOWN, ENTER, KEY_R, PAUSE, SHOT, SKIP, UP};
use crate::chain::task::{Chain, Ret};
use crate::textsurface::Text as Txt;
use crate::core::types::D3dColor;

use crate::textsurface::SjisString;

// Calc 0x449399 at prio 4, draw 0x449487 at prio 3.
pub const CALC_PRIO: u16 = 4;
pub const DRAW_PRIO: u16 = 3;
// music00.anm in ANM slot 0x17 (16 §5.1).
const ANM_SLOT: usize = 23;
// Comment display copies 64 bytes of a line into a zeroed 0x42 buffer (16 §5.1 QUIRK: longer lines are cut).
const COMMENT_SHOWN: usize = 64;
// The draw shows 10 rows (16 §5.2).
const ROWS: i32 = 10;
// text.anm (slot 0) scripts: comment line k = 10 + k, playing title 0x11 (16 §5.3).
const COMMENT_SCRIPT: usize = 10;
const TITLE_SCRIPT: usize = 0x11;
// Comment / title text colour, COLORREF 0xFFE0C0 = RGB (192, 224, 255), and mode arg 0x300000 (16 §5.3).
const COMMENT_COLOUR: u32 = 0x00FF_E0C0;
const COMMENT_MODE: i32 = 0x0030_0000;
// The one-byte cursor string 0x7F: ascii.anm sprite 126, a ▶ glyph (12 §2.9).
const CURSOR: &str = "\u{7f}";

// PLST+0x208 heard flags → object +0xC + 4i (16 §5.1); playing in the music room never sets them.
fn heard_flags(plst: &[u8; MAX_ENTRIES]) -> [bool; MAX_ENTRIES] {
    plst.map(|f| f != 0)
}

// Title-list text of an entry (16 §5.2): (text, COLORREF colour, mode arg).
fn row_text(e: &Entry, heard: bool) -> (Txt, u32, i32) {
    if heard {
        (Txt::new(e.title.clone()), 0x00C0_E0FF, 0x0030_2080)
    } else {
        (Builtin::Unknown8.txt(), 0x0080_A0C0, 0x0010_0040)
    }
}

// Comment line k of the selected entry (16 §5.3): the real comment if heard or playing, else the warning; cut to
// 64 bytes.
fn comment_text(e: &Entry, heard: bool, playing: bool, k: usize) -> Txt {
    if heard || playing {
        let l = e
            .comments
            .get(k)
            .map(SjisString::as_bytes)
            .unwrap_or_default();
        Txt::new(SjisString(l[..l.len().min(COMMENT_SHOWN)].to_vec()))
    } else {
        Builtin::MusicWarning(k as u8).txt()
    }
}

// Up (16 §5.3 state 1 step 1): cursor − 1; below 0 → last entry with the last 10 rows shown. Returns (cursor, top).
fn cursor_up(cursor: i32, top: i32, n: i32) -> (i32, i32) {
    let c = cursor - 1;
    if c < 0 {
        (n - 1, (n - ROWS).max(0))
    } else if c < top {
        (c, c)
    } else {
        (c, top)
    }
}

// Down (16 §5.3 state 1 step 2): cursor + 1; past the end → 0 / top 0; top follows when cursor − 10 ≥ top.
fn cursor_down(cursor: i32, top: i32, n: i32) -> (i32, i32) {
    let c = cursor + 1;
    if c >= n {
        (0, 0)
    } else if top <= c - ROWS {
        (c, c - ROWS + 1)
    } else {
        (c, top)
    }
}

// Multi-bit edge of the music-room key masks (16 §5.3): (cur & m) ≠ 0 and ≠ (prev & m).
fn mask_edge(inp: &crate::unsorted::Input, m: u16) -> bool {
    inp.held & m != 0 && inp.held & m != inp.prev & m
}

// GDI COLORREF 0x00BBGGRR → RGB (10 §6).
fn colorref(c: u32) -> [u8; 3] {
    [c as u8, (c >> 8) as u8, (c >> 16) as u8]
}

// VM +0x1F0 colour as D3DCOLOR 0xAARRGGBB, for `AsciiText::SetColor`.
fn vm_argb(vm: &Sprite) -> u32 {
    D3dColor::from_bgra(vm.color).0
}

// Entry / row number as the object's int fields hold it (at most 32 entries, 16 §5.1).
#[expect(clippy::cast_possible_wrap, reason = "counts < 32 (16 §5.1)")]
fn int(v: usize) -> i32 {
    v as i32
}

// SpriteEngine::RenderText (10 §6), font 15: the rasteriser gets x = u0 and the texture-row width and replaces the whole
// 15-row strip; the outline is always black, `mode` only selects ±1 (−1) / ±2 px. Sets VM flag bit 0.
fn render_vm(ctx: &mut Ctx, vm: &mut Sprite, s: Txt, colour: u32, mode: i32) {
    let slot = usize::from(vm.anm_slot.max(0).cast_unsigned());
    let Some(sp) = ctx
        .w
        .anm
        .sprite(slot, usize::from(vm.sprite_index.max(0).cast_unsigned()))
        .copied()
    else {
        return;
    };
    let t = ctx.rec.texture(sp.tex);
    #[expect(
        clippy::cast_sign_loss,
        reason = "ftol of the strip's texel row (10 §6); uv is never negative"
    )]
    let (w, tx, ty) = (
        t.width,
        (sp.uv[0] * t.width as f32).round(),
        (sp.uv[1] * t.height as f32).round() as u32,
    );
    ctx.rec.text(TextCmd {
        dst: sp.tex,
        y: ty,
        w,
        size: 15,
        text: s.raw,
        color: colorref(colour),
        x: tx,
        edge: tx + sp.w,
        outline: mode,
    });
    vm.flags |= spriteengine::F_VISIBLE;
}

// The 0x6A28-byte music-room object at 0x17CF4C8 (structs.md). Zeroed at register: every VM is inert until
// a script is set (§5.2).
#[derive(Default, Clone)]
pub struct MusicScreen {
    entries: Vec<Entry>,
    // +0xC + 4i: heard flags copied from PLST+0x208 at init (15 §2).
    heard: [bool; MAX_ENTRIES],
    // +0x6C sub-frame, +0x70 state, +0x74 cursor, +0x78 playing entry (0 at init), +0x7C top row.
    sub_frame: i32,
    state: i32,
    cursor: i32,
    playing: i32,
    pub(crate) top: i32,
    // VM +0x88: music00.anm script 0.
    pub(crate) bg: Sprite,
    // VM 0x32C + i·0x2A4: music00.anm script i + 1, one per entry.
    pub(crate) rows: Vec<Sprite>,
    // VM 0x5508 + k·0x2A4: text.anm script 10 + k from the first reveal.
    pub(crate) comments: [Sprite; COMMENT_LINES],
    // VM +0x6784 (8th VM of that array): playing title, text.anm script 0x11.
    title: Sprite,
    // Surface slot 0: music.jpg.
    pub(crate) surface: Option<TexId>,
    // Calc returned 0 on the exit frame; the on-remove also removes the draw node (16 §5.3 step 1).
    pub(crate) removed: bool,
}

impl MusicScreen {
    fn n(&self) -> i32 {
        int(self.entries.len())
    }

    // Rows top..end shown by the draw, at y = 18·(i − top + 1) + 84 (16 §5.2).
    pub(crate) fn row_end(&self) -> i32 {
        (self.top + ROWS).min(self.n())
    }

    fn row_y(top: i32, i: i32) -> f32 {
        (18 * (i - top + 1) + 104 - 20) as f32
    }

    // The title is drawn at a forced pos and colour 0xFFFFFFFF, both restored after (16 §5.2).
    pub(crate) fn shown_title(&self) -> Sprite {
        let mut t = self.title.clone();
        t.pos = [320.0, 52.0, 0.0];
        t.color = [255; 4];
        t
    }

    // Selected row interrupt 1, the others 2 (16 §5.3).
    fn interrupt_rows(&mut self) {
        for (i, vm) in self.rows.iter_mut().enumerate() {
            vm.pending_interrupt = if int(i) == self.cursor { 1 } else { 2 };
        }
    }

    fn interrupt_comments(&mut self, n: u16) {
        for vm in &mut self.comments {
            vm.pending_interrupt = n;
        }
    }

    // App::PlayMusic(entry[playing].file, 0) 0x447F21 (02 §4): marks flag 0 heard, not the chosen track, only in
    // music mode 1/2 and not in replay playback or demo. The App flag 13 `Bgm_StreamStart` restart is part of
    // `play_bgm`, which always restarts the stream.
    fn play(&mut self, ctx: &mut Ctx) {
        let Some(e) = self.entries.get(spriteengine::table_index(self.playing)) else {
            return;
        };
        ctx.w.bgm.play_bgm(&String::from_utf8_lossy(&e.file));
        // App::PlayMusic(entry[playing].file, 0) 0x447F21 marks track 0 (the title theme), not the chosen track,
        // only in music mode 1/2 and outside replay playback / demos (02 §4, 16 §5.3).
        ctx.w.game.mark_music_heard(0);
    }

    // Comment line k = 0..6 (16 §5.3 state 1 step 3): AnmLoaded::StartScript(text.anm 10 + k), interrupt 1; empty →
    // flag bit 1 cleared and nothing rendered, else bit 1 set and rendered.
    fn reveal(&mut self, ctx: &mut Ctx, k: usize) {
        let Some(e) = self.entries.get(spriteengine::table_index(self.cursor)) else {
            return;
        };
        let c = spriteengine::table_index(self.cursor);
        let s = comment_text(e, self.heard[c], self.cursor == self.playing, k);
        let vm = &mut self.comments[k];
        ctx.w
            .anm
            .file_set_script(&mut ctx.w.rng, vm, 0, COMMENT_SCRIPT + k);
        vm.pending_interrupt = 1;
        if s.raw.is_empty() {
            vm.flags &= !spriteengine::F_ENABLED;
        } else {
            vm.flags |= spriteengine::F_ENABLED;
            render_vm(ctx, vm, s, COMMENT_COLOUR, COMMENT_MODE);
        }
    }

    // MusicScreen::UpdateIntro 0x448A65 (16 §5.3).
    fn update_intro(&mut self) {
        if self.sub_frame == 0 {
            self.interrupt_rows();
            self.interrupt_comments(1);
        }
        if self.sub_frame > 7 {
            self.state = 1;
        }
    }

    // MusicScreen::UpdateList 0x448B16 (16 §5.3): independent tests on the raw input word in this order; returns true on
    // exit (Ctrl, R and the sub-frame step are skipped).
    fn update_list(&mut self, ctx: &mut Ctx) -> bool {
        let inp = ctx.w.input;
        if inp.pressed_or_repeat(UP) {
            (self.cursor, self.top) = cursor_up(self.cursor, self.top, self.n());
            self.interrupt_rows();
            self.interrupt_comments(2);
            self.sub_frame = 0;
        }
        if inp.pressed_or_repeat(DOWN) {
            (self.cursor, self.top) = cursor_down(self.cursor, self.top, self.n());
            self.interrupt_rows();
            self.interrupt_comments(2);
            self.sub_frame = 0;
        }
        // Reveal at sub-frames 10, 12, …, 22; the sub-frame is always even here.
        let sf = self.sub_frame;
        if sf < 30 && (10..=22).contains(&sf) && sf % 2 == 0 {
            self.reveal(ctx, spriteengine::table_index(sf - 10) / 2);
        }
        if mask_edge(&inp, SHOT | ENTER) {
            self.playing = self.cursor;
            self.play(ctx);
            self.sub_frame = 0;
            let c = spriteengine::table_index(self.cursor);
            if let Some(e) = self.entries.get(c) {
                // Comment line 0 (`No.N <title>`) of the entry, as the comment it is (16 §5.3 step 4).
                let s = comment_text(e, true, true, 0);
                ctx.w
                    .anm
                    .file_set_script(&mut ctx.w.rng, &mut self.title, 0, TITLE_SCRIPT);
                self.title.pending_interrupt = 1;
                render_vm(ctx, &mut self.title, s, COMMENT_COLOUR, COMMENT_MODE);
            }
        }
        if mask_edge(&inp, BOMB | PAUSE) {
            // The loading banner and screen capture (0x44886F) are done by the App's 8 → 1 switch.
            ctx.w.game.request(crate::core::types::SceneId::Menu);
            return true;
        }
        if mask_edge(&inp, SKIP) {
            ctx.w.bgm.fade_bgm(8.0, ctx.w.anm.speed);
        }
        if mask_edge(&inp, KEY_R) {
            self.play(ctx);
        }
        self.sub_frame += 1;
        false
    }
}

impl MusicScreen {
    // MusicScreen::AddedCallback 0x44970F.
    pub(crate) fn added_callback(&mut self, ctx: &mut Ctx, chain: Chain, _: u8) -> anyhow::Result<()> {
        if chain != Chain::Calc {
            return Ok(());
        }
        match ctx
            .archive
            .present()
            .image("music.jpg")
            .and_then(|b| ctx.rec.load_image("music.jpg", &b))
        {
            Ok(t) => self.surface = Some(t),
            Err(e) => log::warn!("music.jpg: {e:#}"),
        }
        ctx.w
            .anm
            .load(&mut ctx.rec, &ctx.archive, ANM_SLOT, "music00.anm")?;
        self.entries = parse_musiccmt(&ctx.archive.read("musiccmt.txt")?);
        self.heard = heard_flags(&ctx.w.game.score.plst.music);
        ctx.w
            .anm
            .set_script(&mut ctx.w.rng, &mut self.bg, ANM_SLOT, 0);
        for i in 0..self.entries.len() {
            let mut vm = Sprite::default();
            ctx.w
                .anm
                .file_set_script(&mut ctx.w.rng, &mut vm, ANM_SLOT, i + 1);
            vm.flags |= spriteengine::F_ANCHOR_X | spriteengine::F_ANCHOR_Y;
            vm.pos = [93.0, (18 * (int(i) + 1) + 104 - 20) as f32, 0.0];
            let (s, c, m) = row_text(&self.entries[i], self.heard[i]);
            render_vm(ctx, &mut vm, s, c, m);
            self.rows.push(vm);
        }
        Ok(())
    }

    // On-remove 0x449C0A.
    pub(crate) fn deleted_callback(&mut self, ctx: &mut Ctx, chain: Chain, _: u8) {
        if chain != Chain::Calc {
            return;
        }
        if let Some(t) = self.surface.take() {
            ctx.rec.free_texture(t);
        }
        ctx.w.anm.unload(&mut ctx.rec, ANM_SLOT);
    }

    // MusicScreen::OnUpdate 0x449399 (16 §5.3): state, sub-frame step, then the VMs. On exit Calc returns 0 at once.
    pub(crate) fn on_update(&mut self, ctx: &mut Ctx, _: u8) -> Ret {
        let s0 = self.state;
        if s0 == 0 {
            self.update_intro();
        } else if self.update_list(ctx) {
            self.removed = true;
            return Ret::Remove;
        }
        if self.state == s0 {
            self.sub_frame += 1;
        } else {
            self.sub_frame = 0;
        }
        self.bg.run(&mut ctx.w.anm, &mut ctx.w.rng);
        for vm in self
            .rows
            .iter_mut()
            .chain(&mut self.comments)
            .chain(std::iter::once(&mut self.title))
        {
            vm.run(&mut ctx.w.anm, &mut ctx.w.rng);
        }
        Ret::Next
    }

    // MusicScreen::OnDraw 0x449487 (16 §5.2).
    // Step: row VM positions, the ASCII queue strings and the VMs' draw writes; the emit draws in the same order.
    pub(crate) fn on_draw(&mut self, ctx: &mut Ctx, _: u8) -> Ret {
        if self.removed {
            return Ret::Remove;
        }
        let prep = |anm: &crate::spritedraw::SpriteEngine, vm: &mut Sprite| {
            let mode = vm.draw_mode;
            anm.prepare(vm, mode);
        };
        prep(&ctx.w.anm, &mut self.bg);
        for i in self.top..self.row_end() {
            let y = Self::row_y(self.top, i);
            let vm = &mut self.rows[spriteengine::table_index(i)];
            let argb = vm_argb(vm);
            vm.pos = [93.0, y, 0.0];
            prep(&ctx.w.anm, vm);
            if i == self.cursor {
                ctx.w
                    .ascii
                    .push(Text::new(93.0 - 60.0, y, CURSOR).argb(argb));
            }
            ctx.w
                .ascii
                .push(Text::new(48.0, y, format!("{:2}.", i + 1)).argb(argb));
        }
        for vm in &mut self.comments {
            prep(&ctx.w.anm, vm);
        }
        ctx.w
            .ascii
            .push(Text::new(320.0, 32.0, "Now Playing").argb(0xFFFF_FFFF));
        let mut title = self.shown_title();
        prep(&ctx.w.anm, &mut title);
        // Only the matrix cache survives the original's pos / colour restore.
        self.title.world_matrix = title.world_matrix;
        self.title.flags = title.flags;
        Ret::Next
    }
}

// musiccmt.txt, the music-room title and comment file (16 §5.1).

// Entry array 32 × 0x292, up to 7 comment lines per entry.
pub const MAX_ENTRIES: usize = 32;
pub const COMMENT_LINES: usize = 7;

// One musiccmt.txt entry (0x292 bytes): Shift-JIS bytes as stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    // +0x00 file name after `@` (`bgm/…mid`).
    pub file: Vec<u8>,
    // +0x40 title.
    pub title: SjisString,
    // +0x82 + k·0x42, up to 7 comment lines.
    pub comments: Vec<SjisString>,
}

fn is_eol(c: u8) -> bool {
    c == b'\r' || c == b'\n'
}

// Parsing: skip to `@`, file name, title line, then up to 7 lines until the next `@`; CR/LF runs after each line
// are skipped, so blank lines are dropped. The original's copies are unbounded; entries past 32 are dropped here.
pub fn parse_musiccmt(data: &[u8]) -> Vec<Entry> {
    let mut p = 0;
    let line = |p: &mut usize| {
        let start = *p;
        while *p < data.len() && !is_eol(data[*p]) {
            *p += 1;
        }
        let s = data[start..*p].to_vec();
        while *p < data.len() && is_eol(data[*p]) {
            *p += 1;
        }
        s
    };
    let mut out = Vec::new();
    while out.len() < MAX_ENTRIES {
        while p < data.len() && data[p] != b'@' {
            p += 1;
        }
        if p >= data.len() {
            break;
        }
        p += 1;
        let file = line(&mut p);
        let title = SjisString(line(&mut p));
        let mut comments = Vec::new();
        while comments.len() < COMMENT_LINES && p < data.len() && data[p] != b'@' {
            comments.push(SjisString(line(&mut p)));
        }
        out.push(Entry {
            file,
            title,
            comments,
        });
    }
    out
}

#[cfg(test)]
mod musiccmt_tests {
    use super::*;

    #[test]
    fn musiccmt_parse() {
        let mut d = b"junk\r\n@bgm/th08_01.mid\r\nTitle A\r\n\r\nc0\r\nc1\r\n".to_vec();
        d.extend_from_slice(
            b"@bgm/th08_00.mid\nTitle B\n1\n2\n3\n4\n5\n6\n7\n8\n@bgm/x.mid\r\nT\r\n",
        );
        let e = parse_musiccmt(&d);
        assert_eq!(e.len(), 3);
        assert_eq!(e[0].file, b"bgm/th08_01.mid");
        assert_eq!(e[0].title.as_bytes(), b"Title A");
        // The blank line is dropped.
        assert_eq!(
            e[0].comments,
            vec![SjisString(b"c0".to_vec()), SjisString(b"c1".to_vec())]
        );
        // At most 7 comment lines; the 8th is skipped on the way to the next `@`.
        assert_eq!(e[1].comments.len(), 7);
        assert_eq!(e[1].comments[6].as_bytes(), b"7");
        assert_eq!(e[2].file, b"bgm/x.mid");
        assert!(e[2].comments.is_empty());
        // The array holds 32 entries.
        assert_eq!(parse_musiccmt(&b"@f\nt\n".repeat(40)).len(), 32);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_list_and_unlock() {
        let e = Entry {
            file: b"bgm/th08_03.mid".to_vec(),
            title: "蠢々秋月".as_bytes().into(),
            comments: vec![vec![b'x'; 68].into(), b"second".as_slice().into()],
        };
        let mut plst = [0u8; MAX_ENTRIES];
        plst[0] = 1;
        plst[3] = 1;
        let h = heard_flags(&plst);
        assert!(h[0] && !h[2] && h[3]);
        let (s, c, o) = row_text(&e, h[2]);
        assert_eq!(
            (s.raw.decode().as_str(), c, o),
            ("？？？？？？？？", 0x0080_A0C0, 0x0010_0040)
        );
        let (_, c, o) = row_text(&e, h[3]);
        assert_eq!((c, o), (0x00C0_E0FF, 0x0030_2080));
        // Comments: real text if heard or playing (cut to 64 bytes), else the warning table.
        let t = |h, p, k| comment_text(&e, h, p, k).raw.decode();
        let warning = |k| Builtin::MusicWarning(k).text();
        assert_eq!(t(true, false, 0), "x".repeat(64));
        assert_eq!(t(false, true, 1), "second");
        assert_eq!(t(true, false, 5), "");
        assert_eq!(t(false, false, 0), warning(0));
        assert_eq!(t(false, false, 1), warning(1));
    }

    #[test]
    fn cursor_window() {
        // Up below 0 → last entry with the last 10 rows shown; Down past the end → 0 / 0 (16 §5.3).
        assert_eq!(cursor_up(0, 0, 21), (20, 11));
        assert_eq!(cursor_up(0, 0, 5), (4, 0));
        assert_eq!(cursor_down(20, 11, 21), (0, 0));
        assert_eq!(cursor_down(9, 0, 21), (10, 1));
        assert_eq!(cursor_down(8, 0, 21), (9, 0));
        assert_eq!(cursor_up(5, 1, 21), (4, 1));
        assert_eq!(cursor_up(1, 1, 21), (0, 0));
    }

    #[test]
    fn key_edges_and_colours() {
        let inp = |held, prev| crate::unsorted::Input {
            held,
            prev,
            ..Default::default()
        };
        // Multi-bit edge: releasing Enter while Shot is held also fires; holding both does not.
        assert!(mask_edge(&inp(SHOT, SHOT | ENTER), SHOT | ENTER));
        assert!(mask_edge(&inp(SHOT | ENTER, SHOT), SHOT | ENTER));
        assert!(!mask_edge(&inp(SHOT | ENTER, SHOT | ENTER), SHOT | ENTER));
        assert!(!mask_edge(&inp(0, SHOT), SHOT | ENTER));
        // COLORREF 0x00BBGGRR.
        assert_eq!(colorref(COMMENT_COLOUR), [192, 224, 255]);
        assert_eq!(colorref(0x00C0_E0FF), [255, 224, 192]);
        // Warning line 4 is one U+3000, not empty.
        let warning = |k| Builtin::MusicWarning(k).text();
        assert_eq!(warning(4), "\u{3000}");
        assert!((1..7).all(|k| warning(k).starts_with('\u{3000}')));
    }

    #[test]
    fn intro_and_input_sub_frames() {
        // Intro: state 1 on the 9th call (sub-frame 8), then the sub-frame restarts at 0 (16 §5.3).
        let mut m = MusicScreen::default();
        let mut calls = 0;
        while m.state == 0 {
            let s0 = m.state;
            m.update_intro();
            m.sub_frame = if m.state == s0 { m.sub_frame + 1 } else { 0 };
            calls += 1;
        }
        assert_eq!((calls, m.sub_frame), (9, 0));
    }
}
