#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Bombs: UpdateBombState, StartBomb, the 16 bombs + dissolve spell, tint, draw step (09 §7, 14 §1–§2; areas 09 §8).
pub(crate) use crate::spritedraw::SpriteEngine;
pub(crate) use crate::spriteengine::{self, Sprite, Timer, table_index};
pub(crate) use crate::out::builtin::Builtin;
pub(crate) use crate::effect::{self, FxEnv, WHITE};
pub(crate) use crate::app::Sys;
pub(crate) use crate::gamemanager::{F_LAST_CAPTURED, F_LAST_SPELL, F_SPELL_PRACTICE};
pub(crate) use crate::unsorted;
pub(crate) use crate::item::ItemManager;
pub(crate) use crate::player::{ANM_SLOT, DISSOLVE_BEGIN, DISSOLVE_END, Player, Stats};
pub(crate) use crate::core::types::{D3dColor, EffectIdx, lo8};
use std::f32::consts::{FRAC_PI_2, PI};

// 192 damage + 192 cancel areas, 0x40 each.
pub const AREAS: usize = 192;
// 128 × 0x16F0 bomb objects at player +0x1028.
pub const OBJS: usize = 128;
// Playfield origin 0x164D2DC / 0x164D2E0 added to VM positions.
pub(crate) const ORIGIN: [f32; 2] = [32.0, 16.0];
// Draw prio of bomb shakes/flashes (13 §3: every code call passes 0x15).
pub(crate) const SCREEN_PRIO: u16 = 0x15;

// Damage / cancel area, 0x40 bytes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Area {
    // +0 x, y.
    pub pos: [f32; 2],
    // +8 radius (0 → rectangle), +0xC growth per frame.
    pub r: f32,
    pub dr: f32,
    // +0x10 rectangle w, h; +0x18 growth per frame.
    pub size: [f32; 2],
    pub dsize: [f32; 2],
    // +0x20 rotation (rectangle tested in the rotated frame).
    pub rot: f32,
    // +0x24 frames; decremented while ≥ 0, freed below 1.
    pub life: i32,
    // +0x28 cancel item type (6 default, −1 none).
    pub item: i32,
    // +0x2C damage per hit.
    pub damage: i32,
    // +0x30 hit counter (cancel) / dealt total (damage).
    pub total: i32,
    // +0x34 max total damage (0 = unlimited).
    pub max: i32,
    // +0x38 damages when life % period == 0.
    pub period: i32,
    // +0x3C active, +0x3D no hit effect.
    pub active: bool,
    pub no_spark: bool,
}

impl Area {
    // Damage-area overlap in Player::CalcDamage (09 §4.5): enemy centre `p`, hitbox size `s` (full w, h).
    // Circle: point test on the centre only, `≤ r²` (the box is ignored); rectangle: inclusive box overlap,
    // the box unrotated in the area's frame.
    pub fn hits_enemy(&self, p: [f32; 2], s: [f32; 2]) -> bool {
        let (w2, h2) = (self.size[0] / 2.0, self.size[1] / 2.0);
        if self.r != 0.0 {
            let (dx, dy) = (self.pos[0] - p[0], self.pos[1] - p[1]);
            return dy * dy + dx * dx <= self.r * self.r;
        }
        if self.rot == 0.0 {
            // Helper 0x451CE0: min = p − s·0.5, max = s·0.5 + p.
            let min = [p[0] - s[0] * 0.5, p[1] - s[1] * 0.5];
            let max = [s[0] * 0.5 + p[0], s[1] * 0.5 + p[1]];
            return self.pos[0] - w2 <= max[0]
                && min[0] <= w2 + self.pos[0]
                && self.pos[1] - h2 <= max[1]
                && min[1] <= h2 + self.pos[1];
        }
        let (dx, dy) = (p[0] - self.pos[0], p[1] - self.pos[1]);
        let (sn, c) = crate::core::fmath::sin_cos_f(-self.rot);
        let d = [dx * c - dy * sn, dx * sn + dy * c];
        -w2 <= s[0] / 2.0 + d[0]
            && d[0] - s[0] / 2.0 <= w2
            && -h2 <= s[1] / 2.0 + d[1]
            && d[1] - s[1] / 2.0 <= h2
    }

    // Cancel-area test (Player::CheckHitAreas): circle distance² < r²; rectangle inside the rotated bounds.
    pub fn contains(&self, p: [f32; 2]) -> bool {
        let (dx, dy) = (p[0] - self.pos[0], p[1] - self.pos[1]);
        if self.r > 0.0 {
            return dx * dx + dy * dy < self.r * self.r;
        }
        let (s, c) = crate::core::fmath::sin_cos_f(-self.rot);
        let (rx, ry) = (dx * c - dy * s, dx * s + dy * c);
        rx.abs() <= self.size[0] / 2.0 && ry.abs() <= self.size[1] / 2.0
    }
}

// Port-only queue: areas created by effect updates (Yukari's boundaries, 14 §2.13); added at the next Player::OnUpdate.
// (damage, area) pairs; held in `Ctx::bomb_areas` / `Sys::areas`.
pub type AreaQueue = Vec<(bool, Area)>;

// Bomb object +0 state.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjState {
    #[default]
    Free = 0,
    Active = 1,
    Exploding = 2,
}

// Bomb object (0x16F0 bytes); fields keep their values between bombs.
#[derive(Clone, Debug, Default)]
pub struct BombObj {
    // +0 state.
    pub state: ObjState,
    // +4.
    pub counter: i32,
    // +8 speed / orbit radius / angular speed, +0xC speed (per bomb).
    pub f8: f32,
    pub fc: f32,
    // +0x10 radians.
    pub angle: f32,
    // +0x14 position, +0x20 centre / spawn point, +0x2C last displacement (Yuyuko).
    pub pos: [f32; 3],
    pub centre: [f32; 3],
    pub disp: [f32; 3],
    // +0x1A0 velocity / radius + radial speed (per bomb).
    pub v: [f32; 3],
    // +0x1AC spin (Sakuya).
    pub spin: f32,
    // +0x1B8 sprite (player ANM file).
    pub vm: Sprite,
    // +0x440 draw offset.
    pub offset: [f32; 3],
    // +0x16DC age (Sakuya).
    pub age: Timer,
    // +0x16E8 / +0x16EC attached damage / cancel area.
    pub darea: Option<usize>,
    pub carea: Option<usize>,
}

// Player bomb fields.
#[derive(Clone, Debug)]
pub struct Bomb {
    // +0xFE0: 0 human bomb, 1 youkai bomb, 2 / 3 last spells, 4 dissolve spell.
    pub index: usize,
    // +0xFE4 frames (999 until StartBomb sets it).
    pub duration: i32,
    // +0xFEC bombs used by the last spell.
    pub used: i32,
    // +0xFF4 T, 0 on the first frame.
    pub timer: Timer,
    // +0xB8828 bomb origin.
    pub origin: [f32; 3],
    pub objs: Vec<BombObj>,
    // Object 0's +0x1B8 VM and the next ones' used as plain VM slots (Marisa beams, Yukari LS).
    pub vms: [Sprite; 5],
    // Port-only: spell name and cut-in data for the GUI banner.
    pub name: Option<Builtin>,
    pub last_spell: bool,
    // Port-only: character row of SPECS (bomb_char).
    pub ch: u8,
    // Port-only: "all items attracted" request for the item manager.
    pub attract: bool,
    // +0xFF0 counter (Reimu LS blast index, ring index n).
    pub n: i32,
    // Port-only scratch: start S, dash target P, return start Q (Alice, Youmu); Sakuya effect-20 slot (None = dummy).
    pub start: [f32; 3],
    pub dash: [f32; 3],
    pub back: [f32; 3],
    pub fx: Option<EffectIdx>,
}

impl Default for Bomb {
    fn default() -> Self {
        Self {
            index: 0,
            duration: 0,
            used: 0,
            timer: Timer::default(),
            origin: [0.0; 3],
            objs: vec![BombObj::default(); OBJS],
            vms: Default::default(),
            name: None,
            last_spell: false,
            ch: 0,
            attract: false,
            n: 0,
            start: [0.0; 3],
            dash: [0.0; 3],
            back: [0.0; 3],
            fx: None,
        }
    }
}

// (name, duration, invulnerability, isLastSpell) per character (Reimu, Yukari, Marisa, Alice, Sakuya, Remilia,
// Youmu, Yuyuko) × (bomb, last spell).
type BombSpec = (Builtin, i32, i32, bool);
pub(crate) const SPECS: [[BombSpec; 2]; 8] = [
    [
        (
            Builtin::Bomb {
                chara: 0,
                last: false,
            },
            200,
            260,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 0,
                last: true,
            },
            200,
            260,
            true,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 1,
                last: false,
            },
            150,
            200,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 1,
                last: true,
            },
            250,
            300,
            true,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 2,
                last: false,
            },
            300,
            350,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 2,
                last: true,
            },
            350,
            380,
            true,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 3,
                last: false,
            },
            210,
            250,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 3,
                last: true,
            },
            230,
            280,
            true,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 4,
                last: false,
            },
            250,
            290,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 4,
                last: true,
            },
            320,
            350,
            true,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 5,
                last: false,
            },
            240,
            290,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 5,
                last: true,
            },
            280,
            320,
            true,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 6,
                last: false,
            },
            220,
            270,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 6,
                last: true,
            },
            250,
            300,
            false,
        ),
    ],
    [
        (
            Builtin::Bomb {
                chara: 7,
                last: false,
            },
            300,
            350,
            false,
        ),
        (
            Builtin::Bomb {
                chara: 7,
                last: true,
            },
            300,
            350,
            true,
        ),
    ],
];
// Youmu LS passes isLastSpell = 0 (14 §2.12 quirk); the dissolve spell is 40 frames in spell practice.
pub(crate) const DISSOLVE: BombSpec = (Builtin::Dissolve, 120, 200, false);
// Colours (D3DCOLOR 0xAARRGGBB) by spec row. Table 0x4C6100, the Reimu LS blasts.
pub(crate) const BLAST_COLOURS: [D3dColor; 7] = [
    D3dColor(0x8FFF_FFFF),
    D3dColor(0x8F00_00FF),
    D3dColor(0x8FFF_00FF),
    D3dColor(0x8FFF_0000),
    D3dColor(0x8FFF_FF00),
    D3dColor(0x8F00_FF00),
    D3dColor(0x8F00_FFFF),
];
// Alice effect 0x28 / 0x2D colours.
pub(crate) const DOLL_FLASH: [D3dColor; 5] = [
    WHITE,
    D3dColor(0xFFFF_D0D0),
    D3dColor(0xFFFF_B0B0),
    D3dColor(0xFFFF_8080),
    D3dColor(0xFFFF_4040),
];
pub(crate) const DOLL_OCTAGON: [D3dColor; 4] = [
    WHITE,
    D3dColor(0xFFFF_D0D0),
    D3dColor(0xFFFF_8080),
    D3dColor(0xFFFF_0000),
];
// Alice LS corner rings 0x2D at T = 120.
pub(crate) const DOLL_LS_CORNERS: [([f32; 2], D3dColor); 4] = [
    ([64.0, 96.0], D3dColor(0xFF00_00F0)),
    ([64.0, 352.0], D3dColor(0xFFF0_0000)),
    ([320.0, 352.0], D3dColor(0xFF00_F000)),
    ([320.0, 96.0], D3dColor(0xFF00_F0F0)),
];
// Effect 12 at the bomb start, also the dissolve ring 0x32.
pub(crate) const START_FX: D3dColor = D3dColor(0xFF40_40FF);
// Alice flash (3: 8, 1, ·) at the blast and the end.
pub(crate) const ALICE_FLASH: D3dColor = D3dColor(0x8FFF_FFFF);
// Sakuya knife hit effect 0, Sakuya LS hit flash every third knife.
pub(crate) const KNIFE_HIT: D3dColor = D3dColor(0xFFFF_80FF);
pub(crate) const KNIFE_LS_FLASH: D3dColor = D3dColor(0x2080_80FF);
// Youmu / Youmu LS effects 0x28 and 0x30, the slash flash.
pub(crate) const YOUMU_FX: D3dColor = D3dColor(0xFF80_80FF);
pub(crate) const YOUMU_LS_FX: D3dColor = D3dColor(0xFFFF_8080);
pub(crate) const YOUMU_FLASH: D3dColor = D3dColor(0xEFFF_FFFF);
// Yuyuko LS butterfly-ring flash.
pub(crate) const YUYUKO_LS_FLASH: D3dColor = D3dColor(0xE0F0_F0F0);
// RGB only (alpha byte 0): spark-ring colour interpolation white → red, playfield rectangles.
pub(crate) const RGB_WHITE: D3dColor = D3dColor(0x00FF_FFFF);
pub(crate) const RGB_RED: D3dColor = D3dColor(0x00FF_0000);
// Background tints C; alpha 0x80.
pub(crate) const TINT_ALPHA: u32 = 0x8000_0000;
pub(crate) const TINT: D3dColor = D3dColor(0x8040_4040);
pub(crate) const TINT_LS: D3dColor = D3dColor(0x8020_20D0);
pub(crate) const TINT_SAKUYA_LS: D3dColor = D3dColor(0x8020_2080);
pub(crate) const TINT_REMILIA: D3dColor = D3dColor(0x80D0_2020);
pub(crate) const TINT_REMILIA_LS: D3dColor = D3dColor(0x80F0_0000);
pub(crate) const TINT_YOUMU_2: D3dColor = D3dColor(0x8000_0030);
pub(crate) const TINT_YUYUKO_LS: D3dColor = D3dColor(0x8080_2020);
// Yuyuko (script, angular speed, radial speed) per group of 16 butterflies.
pub(crate) const YUYUKO_GROUPS: [(usize, f32, f32); 4] = [
    (0x12, PI / 240.0, 2.0),
    (0x13, -PI / 240.0, 2.0),
    (0x12, PI / 200.0, 1.5),
    (0x13, -PI / 200.0, 1.5),
];
// Boundary angles of Yukari.
pub(crate) const BOUNDARY_ANGLES: [f32; 4] = [PI / 4.0, 3.0 * PI / 8.0, PI / 2.0, 5.0 * PI / 8.0];

// Vector2::SetPolar (05 §10).
pub(crate) fn polar(a: f32, r: f32) -> [f32; 2] {
    let v = crate::core::fmath::polar(a, r);
    [v[0], v[1]]
}

// Reimu orbs `call; fmul` (05 §10 trig sites): sin/cos·r rounded once, then + centre.
pub(crate) fn sin_r(a: f32, r: f32) -> f32 {
    crate::core::fmath::sin_mul(a, f64::from(r))
}

pub(crate) fn cos_r(a: f32, r: f32) -> f32 {
    crate::core::fmath::cos_mul(a, f64::from(r))
}

pub(crate) fn xy(p: [f32; 3]) -> [f32; 2] {
    [p[0], p[1]]
}

pub(crate) fn len(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

// Screen effects (13 §3): shake (1: p0, p1, p2), flash (3: p0, p1, colour). p0 is the duration the
// original passes in EDX.
pub(crate) fn shake(dur: i32, a0: i32, a1: i32, sys: &mut Sys) {
    sys.fx.screen(1, dur, a0, a1, 0, SCREEN_PRIO);
}

pub(crate) fn flash(dur: i32, repeats: i32, colour: D3dColor, sys: &mut Sys) {
    sys.fx
        .screen(3, dur, repeats, colour.0.cast_signed(), 0, SCREEN_PRIO);
}

// EffectManager::SpawnEffect (13 §2.2) of `n` effects; None = the dummy.
pub(crate) fn spawn(
    anm: &mut SpriteEngine,
    sys: &mut Sys,
    kind: u8,
    pos: [f32; 3],
    n: i32,
    c: D3dColor,
) -> Option<EffectIdx> {
    sys.fx.spawn_at(anm, sys.rng, FxEnv::new(kind, pos, c), n)
}

// Object index (< OBJS) as the original's int loop counter.
#[expect(clippy::cast_possible_wrap, reason = "k < 128")]
pub(crate) fn obj_int(k: usize) -> i32 {
    k as i32
}

// Damage-area fields the bombs set after the creator: +0x38 period, +0x34 max total, +0x3D no hit effect.
#[derive(Clone, Copy)]
pub(crate) struct Hit {
    pub(crate) period: i32,
    pub(crate) max: i32,
    pub(crate) no_spark: bool,
}

impl Hit {
    // Period only: max 0 (unlimited), hit effect on.
    pub(crate) const fn every(period: i32) -> Self {
        Self {
            period,
            max: 0,
            no_spark: false,
        }
    }
}

// Ring 0x35 arguments of `spark_ring`.
#[derive(Clone, Copy)]
pub(crate) struct SparkRing {
    // Ring counter n (fixed slot 4 + n % 4).
    pub(crate) n: i32,
    pub(crate) waves: i32,
    // Scale.x start → end over 30 frames; None = constant 64.
    pub(crate) width: Option<(f32, f32)>,
    // VM pos end (radius, amplitude).
    pub(crate) end: [f32; 3],
    // Marisa LS odd n: script 0x5C.
    pub(crate) alt: bool,
}

// Table 0x4C7AD0: teams take the human member's bomb for even indexes, the youkai member's for odd.
pub fn bomb_char(shot: u8, index: usize) -> u8 {
    if shot >= 4 {
        shot - 4
    } else {
        shot * 2 + (index & 1) as u8
    }
}

impl Player {
    // First inactive slot of the half; index 191 reused when full (creators).
    fn free_slot(v: &[Area]) -> usize {
        v.iter().position(|a| !a.active).unwrap_or(AREAS - 1)
    }

    // Creators 0x44DF00 / 0x44DE60 / 0x44E040 / 0x44DFA0.
    pub fn cancel_circle(&mut self, pos: [f32; 2], r: f32, dr: f32, life: i32, item: i32) -> usize {
        let i = Self::free_slot(&self.cancel_areas);
        self.cancel_areas[i] = Area {
            pos,
            r,
            dr,
            life,
            item,
            period: 1,
            active: true,
            ..Area::default()
        };
        i
    }

    pub fn cancel_rect(&mut self, pos: [f32; 2], size: [f32; 2], item: i32, life: i32) -> usize {
        let i = Self::free_slot(&self.cancel_areas);
        self.cancel_areas[i] = Area {
            pos,
            size,
            life,
            item,
            period: 1,
            active: true,
            ..Area::default()
        };
        i
    }

    pub fn damage_circle(
        &mut self,
        pos: [f32; 2],
        r: f32,
        dr: f32,
        damage: i32,
        life: i32,
    ) -> usize {
        let i = Self::free_slot(&self.damage_areas);
        self.damage_areas[i] = Area {
            pos,
            r,
            dr,
            life,
            damage,
            period: 1,
            item: 6,
            active: true,
            ..Area::default()
        };
        i
    }

    pub fn damage_rect(&mut self, pos: [f32; 2], size: [f32; 2], damage: i32, life: i32) -> usize {
        let i = Self::free_slot(&self.damage_areas);
        self.damage_areas[i] = Area {
            pos,
            size,
            life,
            damage,
            period: 1,
            item: 6,
            active: true,
            ..Area::default()
        };
        i
    }

    // Damage circle / rect with period, max and the +0x3D no-hit-effect flag set by the bomb.
    pub(crate) fn dc(&mut self, pos: [f32; 2], r: f32, dr: f32, dmg: i32, life: i32, hit: Hit) -> usize {
        let i = self.damage_circle(pos, r, dr, dmg, life);
        let a = &mut self.damage_areas[i];
        (a.period, a.max, a.no_spark) = (hit.period, hit.max, hit.no_spark);
        i
    }

    pub(crate) fn dr(
        &mut self,
        pos: [f32; 2],
        size: [f32; 2],
        dmg: i32,
        life: i32,
        period: i32,
        no_spark: bool,
    ) -> usize {
        let i = self.damage_rect(pos, size, dmg, life);
        let a = &mut self.damage_areas[i];
        (a.period, a.no_spark) = (period, no_spark);
        i
    }

    pub fn take_queued_areas(&mut self, q: &mut AreaQueue) {
        for (damage, a) in std::mem::take(q) {
            let v = if damage {
                &mut self.damage_areas
            } else {
                &mut self.cancel_areas
            };
            let i = Self::free_slot(v);
            v[i] = a;
        }
    }

    // Area update, start of Player::OnUpdate: an area created with life 0 exists for exactly one pass.
    pub fn update_areas(&mut self) {
        for a in self
            .damage_areas
            .iter_mut()
            .chain(self.cancel_areas.iter_mut())
            .filter(|a| a.active)
        {
            if a.life >= 0 {
                a.life -= 1;
                a.r += a.dr;
                a.size[0] += a.dsize[0];
                a.size[1] += a.dsize[1];
            }
            if a.life < 1 {
                a.active = false;
            }
        }
    }

    // UpdateBombState 0x44C650.
    pub fn update_bomb_state(
        &mut self,
        anm: &mut SpriteEngine,
        inp: &unsorted::Input,
        items: &mut Option<&mut ItemManager>,
        sys: &mut Sys,
    ) {
        // 09 §1.1: a forced-start call (+6 set, +0xE2A68 == 1) jumps straight to the bomb start, past the
        // +0xE2A6C decrement, the bombing branch and the start tests.
        if self.forced_bomb != 0 && self.deathbomb == 1 {
            self.start_bomb(anm, true, sys);
            self.bomb_calc(anm, items, sys);
            self.bomb.timer.tick(anm.speed);
            return;
        }
        if self.bomb_cooldown != 0 {
            self.bomb_cooldown -= 1;
        }
        if !self.bombing {
            // A level test on the held bomb bit (no edge), so holding bomb chains bombs.
            let start = inp.down(unsorted::BOMB)
                && !self.env.dialogue
                && self.deathbomb != 0
                && self.stats.bombs >= 1.0
                && self.bomb_cooldown == 0;
            // +0xE2A7C drops on a failed normal start test, so it stays 1 through the end frame (09 §1.1).
            if !start {
                self.bomb_active = false;
                return;
            }
            // Special mode: SE 0x29 only on a new press (the function's only edge test); +0xE2A7C kept (09 §1.1).
            if self.special(*sys.flags) || *sys.flags & F_SPELL_PRACTICE != 0 {
                if inp.pressed(unsorted::BOMB) {
                    sys.sound.queue_sound(0x29);
                }
                return;
            }
            // State 1 test is redundant: the counter is 0 throughout state 1 (09 §6.3).
            if matches!(self.state, 1) {
                return;
            }
            // The bomb calc fn runs immediately on the start frame; that branch returns before the gauge add.
            self.start_bomb(anm, false, sys);
            self.bomb_calc(anm, items, sys);
            self.bomb.timer.tick(anm.speed);
            return;
        }
        if self.bomb.timer.cur < self.bomb.duration {
            self.bomb_calc(anm, items, sys);
            self.bomb.timer.tick(anm.speed);
        } else {
            // End: speed multipliers 1, bombing 0; no tint-off here (06 §10.2); index 4 per 14 §2.17.
            // +0xE2A7C is not cleared here (09 §1.1).
            self.speed_mult = [1.0; 2];
            self.bombing = false;
            sys.gui.push(crate::spellcard::Req::PlayerHide);
            if self.bomb.index == 4 {
                *sys.flags &= !(F_LAST_SPELL | F_LAST_CAPTURED);
                self.dissolve_req |= DISSOLVE_END;
                flash(30, 1, WHITE, sys);
            }
        }
        // Quirk kept: forced gauge add also on the end frame, with the old index.
        if self.bomb.index < 4 {
            let d = 26000 / self.bomb.duration.max(1);
            self.stats
                .gauge_add(if self.bomb.index & 1 == 1 { d } else { -d });
        }
    }

    // Bomb start: index from focus / last-spell request, bomb cost, checksum (0x44E2E0), rank −200,
    // counter += 6 (cap sht +8). The statistics word bit is never read (15 §3).
    fn start_bomb(&mut self, anm: &mut SpriteEngine, forced: bool, sys: &mut Sys) {
        self.forced_bomb = 0;
        // HUD bombs field := 2 (12 §5.3 writers).
        sys.panel.mark_bombs(2);
        let mut index = 4;
        // In special mode (bits 7–8) the whole cost block is skipped: no unfreeze, bombs, counters or checksums.
        if !self.special(*sys.flags) {
            // Order: silhouette (VM bit 17) off, deathbomb ring ended, bullets unfrozen, SpriteEngine::ResetColorModulation.
            self.vm.flags &= !spriteengine::F_COLOR2;
            sys.fx.free(effect::FIXED_BASE + effect::FIX_DEATH);
            self.set_freeze_bullets(sys.flags, false);
            anm.tint_off();
            let rng = &mut *sys.rng;
            index = self.focus.min(1) as usize;
            if self.last_spell != 0 {
                index = 1 - index + 2;
                let b = self.stats.bombs;
                // Forced or < 2 bombs: GameManager::SetBombs(0) 0x406F30, no RNG; 2 bombs: AddBombs(−2), 4 draws.
                if forced || b < 2.0 {
                    self.bomb.used = b as i32;
                    self.stats.bombs = 0.0;
                } else {
                    self.bomb.used = 2;
                    self.stats.add_bombs(-2.0, rng);
                }
                // HSCR +0x78, 0x164CFAC (15 §2.3).
                self.stats.rec.last_spells += 1;
            } else {
                self.stats.add_bombs(-1.0, rng);
                // HSCR +0x74, 0x164CFA8 (15 §2.3).
                self.stats.rec.bombs += 1;
            }
            // GameManager::AddBombsUsed 0x44E2E0(1): stats +0x84 and a checksum.
            self.stats.bombs_used += 1;
            Stats::checksum(rng);
        }
        // Port-only debug override (TH08_BOMB=<0–4>, 4 = dissolve spell).
        if let Some(i) = self.debug_bomb {
            index = i;
        }
        self.last_spell = 0;
        self.bombing = true;
        self.bomb_active = true;
        self.bombs_started += 1;
        self.bomb.index = index;
        self.bomb.timer.set(0);
        self.bomb.duration = 999;
        self.bomb.ch = bomb_char(self.shot_type, index);
        self.stats.rank(sys.rank, -200);
        self.deathbomb = (self.deathbomb + 6).min(self.sht.deathbomb);
    }

    // StartBomb 0x40BE30: banner, duration, state 3 + invulnerability, ring, objects freed (other
    // fields kept), items attracted, origin = p.
    fn bomb_begin(&mut self, anm: &mut SpriteEngine, spec: BombSpec, sys: &mut Sys) {
        self.bomb.name = Some(spec.0);
        self.bomb.last_spell = spec.3;
        let face = if self.bomb.index == 4 {
            -1
        } else {
            i32::from(self.bomb.ch & 1)
        };
        sys.gui.push(crate::spellcard::Req::PlayerShow {
            face,
            name: spec.0,
            last: spec.3,
        });
        self.bomb.duration = spec.1;
        self.state = 3;
        self.state_timer.set(spec.2);
        crate::effect::invuln_ring(sys.fx, anm, sys.rng, self.pos, spec.2);
        self.invuln_ring = true;
        self.bomb
            .objs
            .iter_mut()
            .for_each(|o| o.state = ObjState::Free);
        self.bomb.attract = true;
        self.bomb.origin = self.pos;
    }

    // Bomb calc fn dispatch (table 0x4C7AD0 fns 0–4); StartBomb runs on the T = 0 frame of each.
    fn bomb_calc(
        &mut self,
        anm: &mut SpriteEngine,
        items: &mut Option<&mut ItemManager>,
        sys: &mut Sys,
    ) {
        let _ = items;
        let t = self.bomb.timer.cur;
        let adv = self.bomb.timer.cur != self.bomb.timer.prev;
        let ls = self.bomb.index & 2 != 0;
        if self.bomb.index == 4 {
            if t == 0 && adv {
                let practice = *sys.flags & F_SPELL_PRACTICE != 0;
                self.bomb_begin(
                    anm,
                    if practice {
                        (DISSOLVE.0, 40, DISSOLVE.2, DISSOLVE.3)
                    } else {
                        DISSOLVE
                    },
                    sys,
                );
                self.dissolve_start(anm, sys);
            }
            return;
        }
        let ch = self.bomb.ch as usize;
        if t == 0 && adv {
            self.bomb_begin(anm, SPECS[ch][usize::from(ls)], sys);
        }
        let b = Bf {
            t,
            adv,
            ls,
            gs: anm.speed,
        };
        match ch {
            0 if ls => self.bomb_reimu_ls(anm, b, sys),
            0 => self.bomb_reimu(anm, b, sys),
            1 => self.bomb_yukari(anm, b, sys),
            2 => self.bomb_marisa(anm, b, sys),
            3 => self.bomb_alice(anm, b, sys),
            4 => self.bomb_sakuya(anm, b, sys),
            5 => self.bomb_remilia(anm, b, sys),
            6 => self.bomb_youmu(anm, b, sys),
            _ => self.bomb_yuyuko(anm, b, sys),
        }
    }

    // "At T = n": the timer advanced and equals n, so nothing fires twice in slow motion.
    pub(crate) fn at(b: Bf, n: i32) -> bool {
        b.adv && b.t == n
    }

    pub(crate) fn obj_script(anm: &mut SpriteEngine, rng: &mut crate::rng::Rng, o: &mut BombObj, script: usize) {
        anm.set_script(rng, &mut o.vm, ANM_SLOT, script);
    }

    // Attached areas follow the object (no-op once the pointers are cleared).
    pub(crate) fn follow(&mut self, k: usize) {
        let o = &self.bomb.objs[k];
        let p = xy(o.pos);
        if let Some(a) = o.darea {
            self.damage_areas[a].pos = p;
        }
        if let Some(a) = o.carea {
            self.cancel_areas[a].pos = p;
        }
    }

    pub(crate) fn areas_off(&mut self, k: usize) {
        let o = &mut self.bomb.objs[k];
        if let Some(a) = o.darea.take() {
            self.damage_areas[a].active = false;
        }
        if let Some(a) = o.carea.take() {
            self.cancel_areas[a].active = false;
        }
    }

    // Runs an object's VM; true when its script has ended.
    pub(crate) fn run_obj(anm: &mut SpriteEngine, rng: &mut crate::rng::Rng, o: &mut BombObj) -> bool {
        o.vm.script.is_none() || o.vm.run(anm, rng)
    }

    pub(crate) fn homing_target(&self) -> Option<[f32; 2]> {
        let t = self.targets[0];
        (t[0] > -100.0).then_some([t[0], t[1]])
    }

    // Shared orb setup of Reimu's bombs.
    fn reimu_orbs(&mut self, anm: &mut SpriteEngine, rng: &mut crate::rng::Rng) {
        let p = self.pos;
        // Start angles are a running f32 sum (0x40C0F0 fld/fadd/fstp), not −π + i·π/8.
        let mut a = -PI;
        for i in 0..16 {
            let c = self.cancel_circle(xy(p), 96.0, 0.0, 200, 6);
            let orb = Hit {
                period: 2,
                max: 200,
                no_spark: true,
            };
            let d = self.dc(xy(p), 64.0, 0.0, 5, 200, orb);
            let o = &mut self.bomb.objs[i];
            Self::obj_script(anm, rng, o, 0x13);
            o.angle = a;
            a += PI / 8.0;
            (o.pos, o.centre, o.f8, o.state) = (p, p, 0.0, ObjState::Active);
            (o.carea, o.darea) = (Some(c), Some(d));
        }
    }

    // Orb impact, rates 64/15 and 128/15 exact. Quirk kept: the C circle is centred on the player, not the orb.
    fn orb_explode(&mut self, anm: &mut SpriteEngine, i: usize, ls: bool, sys: &mut Sys) {
        self.areas_off(i);
        let p = xy(self.pos);
        let q = self.bomb.objs[i].pos;
        self.cancel_circle(p, 64.0, 64.0 / 15.0, 30, 6);
        if ls {
            let hit = Hit {
                max: 50,
                ..Hit::every(5)
            };
            self.dc(xy(q), 64.0, 128.0 / 15.0, 25, 15, hit);
        } else {
            self.dc(xy(q), 64.0, 12.8, 500, 12, Hit::every(4));
        }
        spawn(anm, sys, 6, q, 8, WHITE);
        let o = &mut self.bomb.objs[i];
        o.state = ObjState::Exploding;
        o.vm.pending_interrupt = 1;
        sys.sound.queue_sound_panned(0xF, q[0]);
        shake(16, 8, 0, sys);
    }

    // 14 §2.1 霊符「夢想妙珠」 0x40C010. (The original's discarded velocity/8 temporary has no effect.)
    fn bomb_reimu(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let p = self.pos;
        if Self::at(b, 0) {
            spawn(anm, sys, 12, p, 1, START_FX);
            self.reimu_orbs(anm, sys.rng);
            sys.sound.queue_sound(0xD);
        }
        // T < 40 spin-out: pos = centre + (sin a, cos a)·radius, radius += 3.2.
        if b.t < 40 {
            for (i, o) in self.bomb.objs[..16]
                .iter_mut()
                .enumerate()
                .filter(|(_, o)| o.state == ObjState::Active)
            {
                o.angle = spriteengine::wrap_add(o.angle, if i % 2 == 0 { -PI / 60.0 } else { PI / 60.0 });
                let prev = o.pos;
                o.pos = [
                    o.centre[0] + sin_r(o.angle, o.f8),
                    o.centre[1] + cos_r(o.angle, o.f8),
                    o.pos[2],
                ];
                o.f8 += 3.2;
                o.v = [o.pos[0] - prev[0], o.pos[1] - prev[1], 0.0];
            }
            for i in 0..16 {
                if self.bomb.objs[i].state == ObjState::Active {
                    self.follow(i);
                }
            }
        }
        if Self::at(b, 40) {
            for o in &mut self.bomb.objs[..16] {
                o.fc = len(xy(o.v));
                o.angle = crate::core::fmath::atan2_f(o.v[1], o.v[0]);
                (o.counter, o.f8) = (0, 8.0);
            }
        }
        // T ≥ 40: homing on advanced frames (1e-6 floor port-only), one-frame C r 128, impact at max or T ≥ dur − 30.
        if b.t >= 40 {
            let target = self.homing_target().unwrap_or(xy(p));
            for i in 0..16 {
                if self.bomb.objs[i].state == ObjState::Active && b.adv {
                    let o = &mut self.bomb.objs[i];
                    let d = [target[0] - o.pos[0], target[1] - o.pos[1]];
                    let k = crate::core::fmath::fmax(len(d) / (o.f8 / 8.0), 1.0);
                    let v = [d[0] / k + o.v[0], d[1] / k + o.v[1]];
                    let l = crate::core::fmath::fmax(len(v), 1e-6);
                    o.f8 = crate::core::fmath::fclamp(l, 1.0, 10.0);
                    o.v = [v[0] * o.f8 / l, v[1] * o.f8 / l, 0.0];
                    let q = xy(o.pos);
                    self.cancel_circle(q, 128.0, 0.0, 0, 6);
                    let dealt = self.bomb.objs[i]
                        .darea
                        .is_some_and(|a| self.damage_areas[a].total >= 200);
                    if dealt || b.t >= self.bomb.duration - 30 {
                        self.orb_explode(anm, i, false, sys);
                    }
                }
                let o = &mut self.bomb.objs[i];
                if o.state == ObjState::Free {
                    continue;
                }
                o.pos[0] += o.v[0] * b.gs;
                o.pos[1] += o.v[1] * b.gs;
                if o.state == ObjState::Active {
                    self.follow(i);
                } else {
                    if b.adv {
                        o.counter += 1;
                    }
                    if o.counter >= 30 {
                        o.state = ObjState::Free;
                    }
                }
            }
        }
        for o in self.bomb.objs[..16]
            .iter_mut()
            .filter(|o| o.state != ObjState::Free)
        {
            Self::run_obj(anm, sys.rng, o);
        }
    }

    // 14 §2.2 神霊「夢想封印　瞬」 0x40C910: orb i explodes at T ≥ dur − 40 − i; blasts every 20 frames from T = 40.
    fn bomb_reimu_ls(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        if Self::at(b, 0) {
            spawn(anm, sys, 12, self.pos, 1, START_FX);
            self.reimu_orbs(anm, sys.rng);
            self.bomb.n = 0;
            sys.sound.queue_sound(0xD);
        }
        for i in 0..16 {
            let o = &mut self.bomb.objs[i];
            if o.state != ObjState::Active {
                continue;
            }
            o.angle = spriteengine::wrap_add(o.angle, if i % 2 == 0 { -PI / 60.0 } else { PI / 60.0 });
            o.pos = [
                o.centre[0] + sin_r(o.angle, o.f8),
                o.centre[1] + cos_r(o.angle, o.f8),
                o.pos[2],
            ];
            if b.t < 40 {
                o.f8 += if i % 2 == 0 { 2.4 } else { 1.2 };
            }
            if b.t >= self.bomb.duration - 40 - obj_int(i) {
                // Quirk kept: the follow write still runs through the old slots, so the impact C circle
                // that reused the just-freed slot moves from p to the orb.
                let (c, d) = (o.carea, o.darea);
                self.orb_explode(anm, i, true, sys);
                let q = xy(self.bomb.objs[i].pos);
                if let Some(a) = d {
                    self.damage_areas[a].pos = q;
                }
                if let Some(a) = c {
                    self.cancel_areas[a].pos = q;
                }
            } else {
                self.follow(i);
            }
        }
        if b.t >= 40 && b.t % 20 == 0 && b.adv {
            // Quirk kept: the first blast uses object 16, every later one reuses object 17. The VM script is set
            // before the RNG point; no player*.anm script draws RNG at time 0, so the order is moot.
            let k = 16 + table_index(self.bomb.n);
            self.bomb.n = 1;
            let colour = BLAST_COLOURS[table_index((b.t / 20) % 7)];
            let point = if let Some(p) = self.homing_target() {
                p
            } else {
                let x = sys.rng.get_random_f32_zero_to_one() * 320.0 + 32.0;
                [x, sys.rng.get_random_f32_zero_to_one() * 384.0 + 32.0]
            };
            let pt = [point[0], point[1], 0.0];
            spawn(anm, sys, 0x31, pt, 1, colour);
            spawn(anm, sys, 0x37, pt, 1, colour);
            let c = self.cancel_circle(point, 64.0, 64.0 / 15.0, 30, 6);
            let d = self.dc(point, 64.0, 128.0 / 15.0, 400, 15, Hit::every(2));
            let o = &mut self.bomb.objs[k];
            Self::obj_script(anm, sys.rng, o, 0x14);
            o.vm.color = colour.to_bgra();
            (o.pos, o.state, o.carea, o.darea) = (pt, ObjState::Active, Some(c), Some(d));
            sys.sound.queue_sound(0xF);
            shake(16, 8, 0, sys);
            flash(8, 1, colour, sys);
        }
        for k in 0..OBJS {
            if self.bomb.objs[k].state == ObjState::Free {
                continue;
            }
            if k >= 16 {
                self.follow(k);
            }
            if Self::run_obj(anm, sys.rng, &mut self.bomb.objs[k]) && k >= 16 {
                self.bomb.objs[k].state = ObjState::Free;
            }
        }
    }

    // Active objects 0..n at pos + offset + playfield origin, z 0, optional rotation z. Step: rotation / pos writes.
    pub(crate) fn step_objs(
        &mut self,
        anm: &SpriteEngine,
        n: usize,
        mode: i32,
        rot: impl Fn(&BombObj) -> Option<f32>,
    ) {
        for o in self.bomb.objs[..n]
            .iter_mut()
            .filter(|o| o.state != ObjState::Free)
        {
            if let Some(a) = rot(o)
                && o.vm.rotation[2] != a
            {
                o.vm.rotation[2] = a;
                o.vm.flags |= spriteengine::F_ROT_DIRTY;
            }
            o.vm.pos = [
                o.pos[0] + o.offset[0] + ORIGIN[0],
                o.pos[1] + o.offset[1] + ORIGIN[1],
                0.0,
            ];
            anm.prepare(&mut o.vm, mode);
        }
    }

    // 14 §2.17 「ディゾルブスペル」 0x40D100: boss flag clearing is done by the enemy manager on DISSOLVE_BEGIN.
    fn dissolve_start(&mut self, anm: &mut SpriteEngine, sys: &mut Sys) {
        let p = self.pos;
        let practice = *sys.flags & F_SPELL_PRACTICE != 0;
        spawn(anm, sys, 12, p, 1, START_FX);
        let i = sys
            .fx
            .spawn_reserved_with_velocity(anm, sys.rng, FxEnv::new(0x32, p, START_FX), 4);
        sys.fx.get(i.idx(), |e| {
            // Ring fields, not the VM scale: the type-50 update copies VM scale.x into the width.
            e.ring.segments = 64;
            e.ring.waves = 6.0;
            (e.ring.width, e.ring.radius, e.ring.start) = (15.0, 8.0, 0.0);
            e.vm.pos = [8.0, 64.0, 0.0];
            e.vm.interp_pos_from(
                if practice { 30 } else { 90 },
                5,
                [8.0, 64.0, 0.0],
                [128.0, 0.0, 0.0],
            );
        });
        sys.sound.queue_sound(0xD);
        self.speed_mult = [0.0; 2];
        self.dissolve_req |= DISSOLVE_BEGIN;
    }

    // Background tint 0x40BC60: ramps over the first/last 60 frames, alpha 0x80; global tint off, then
    // a stage tint request for the next Stage::OnDraw and the +0x646C "bomb drew" flag.
    fn tint(&self, anm: &mut SpriteEngine, c: D3dColor) {
        let (t, dur) = (self.bomb.timer.cur, self.bomb.duration);
        // Low byte of the ramped channel (the original masks with 0xFF).
        let ch = |v: u8| -> u8 {
            let v = i32::from(v);
            let x = if t < 60 {
                128 + (v - 128) * t / 60
            } else if t >= dur - 60 {
                128 + (v - 128) * (dur - t) / 60
            } else {
                v
            };
            lo8(x)
        };
        anm.tint_off();
        let a = D3dColor(TINT_ALPHA).a();
        anm.request_tint(D3dColor::from_bgra([ch(c.b()), ch(c.g()), ch(c.r()), a]).0);
        anm.bomb_drew = true;
    }

    // Bomb draw functions (table 0x4C7AD0 fns 5–9), called from the player draw (prio 9). Step: tint requests
    // and VM writes; every tint call precedes the draws of its branch, so the emit sees the same tint.
    pub fn step_bomb(&mut self, anm: &mut SpriteEngine) {
        if !self.bombing {
            return;
        }
        let t = self.bomb.timer.cur;
        let ls = self.bomb.index & 2 != 0;
        if self.bomb.index == 4 {
            let c = if t < 60 {
                TINT
            } else {
                let g = ((t - 60) * 176 / 60 + 64).cast_unsigned();
                D3dColor(TINT_ALPHA | g << 16 | g << 8 | g)
            };
            self.tint(anm, c);
            return;
        }
        let p = self.pos;
        match self.bomb.ch {
            0 => {
                self.tint(anm, if ls { TINT_LS } else { TINT });
                self.step_objs(anm, if ls { OBJS } else { 16 }, 0, |_| None);
            }
            1 => {
                self.tint(anm, if ls { TINT_LS } else { TINT });
                if ls {
                    let o = self.bomb.objs[0].pos;
                    for vm in &mut self.bomb.vms[..2] {
                        vm.pos = [
                            o[0] + ORIGIN[0] + vm.pos_offset[0],
                            o[1] + ORIGIN[1] + vm.pos_offset[1],
                            0.0,
                        ];
                        anm.prepare(vm, 2);
                    }
                }
            }
            2 => {
                self.tint(anm, TINT);
                for (i, vm) in self.bomb.vms.iter_mut().enumerate() {
                    let a = i as f32 * PI / 15.0 - FRAC_PI_2 - 2.0 * PI / 15.0;
                    let d = polar(a, vm.sprite_w * vm.scale[0] / 2.0);
                    vm.pos = [p[0] + d[0] + ORIGIN[0], p[1] + d[1] + ORIGIN[1], 0.0];
                    if vm.rotation[2] != a {
                        vm.rotation[2] = a;
                        vm.flags |= spriteengine::F_ROT_DIRTY;
                    }
                    anm.prepare(vm, 2);
                }
            }
            3 if !ls => self.tint(anm, TINT),
            3 => {
                if !(90..=220).contains(&t) {
                    self.tint(anm, TINT_LS);
                } else if t <= 120 {
                    // c = (T − 90)·208/30, R (c/5 − 48) mod 256, G = B = c + 32.
                    let c = ((t - 90) * 208 / 30).cast_unsigned();
                    let r = (c / 5).wrapping_sub(48) & 0xFF;
                    self.tint(
                        anm,
                        D3dColor(TINT_ALPHA | r << 16 | (c + 32) << 8 | (c + 32)),
                    );
                }
            }
            4 => {
                self.tint(anm, if ls { TINT_SAKUYA_LS } else { TINT });
                self.step_objs(anm, 96, 2, |o| Some(o.angle));
            }
            5 => self.tint(anm, if ls { TINT_REMILIA_LS } else { TINT_REMILIA }),
            6 => {
                // Two `Bomb_DrawTint` calls from T 70, averaged by the stage request.
                self.tint(anm, TINT);
                if t >= 70 {
                    self.tint(anm, TINT_YOUMU_2);
                }
            }
            _ => {
                self.tint(anm, if ls { TINT_YUYUKO_LS } else { TINT });
                let n = if ls { OBJS } else { 96 };
                self.step_objs(anm, n, 2, |o| {
                    Some(crate::core::fmath::atan2_f(o.disp[1], o.disp[0]))
                });
            }
        }
    }
}

// Per-frame bomb context: T, timer advanced, last spell, game speed.
#[derive(Clone, Copy)]
pub(crate) struct Bf {
    pub(crate) t: i32,
    pub(crate) adv: bool,
    pub(crate) ls: bool,
    pub(crate) gs: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Text commands carry Shift-JIS; every port literal must round-trip so the raster sees the same characters.
    fn round_trips(s: &str) {
        assert_eq!(crate::textsurface::encode(s).decode(), s);
    }

    #[test]
    fn spell_names_are_sjis() {
        SPECS.iter().flatten().for_each(|s| round_trips(s.0.text()));
    }

    fn press(bits: u16) -> unsorted::Input {
        let mut i = unsorted::Input {
            raw: bits,
            ..Default::default()
        };
        i.tick();
        i
    }

    fn ready(shot: u8) -> (Player, SpriteEngine) {
        let mut p = Player {
            state: 0,
            focus: 0,
            shot_type: shot,
            deathbomb: 18,
            ..Player::default()
        };
        p.stats.bombs = 3.0;
        (p, SpriteEngine::default())
    }

    fn shakes_at(
        p: &mut Player,
        anm: &mut SpriteEngine,
        ls: bool,
        t: i32,
        sys: &mut Sys,
    ) -> Vec<[i32; 4]> {
        sys.fx.take_screen();
        let b = Bf {
            t,
            adv: true,
            ls,
            gs: 1.0,
        };
        match p.bomb.ch {
            3 => p.bomb_alice(anm, b, sys),
            _ => p.bomb_sakuya(anm, b, sys),
        }
        sys.fx
            .take_screen()
            .into_iter()
            .filter(|s| s.0 == 1)
            .map(|s| s.1)
            .collect()
    }

    // 14 §2.7 / §2.8: the shake duration is the EDX argument: Sakuya (1: 120, 4, 1) every window frame,
    // Sakuya LS (1: 50, 4, 1) once at T = 0.
    #[test]
    fn sakuya_shakes() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(8);
        p.bomb.ch = 4;
        assert!(shakes_at(&mut p, &mut anm, false, 0, sys).is_empty());
        assert_eq!(
            shakes_at(&mut p, &mut anm, false, 21, sys),
            [[120, 4, 1, 0]]
        );
        let (mut p, mut anm) = ready(8);
        p.bomb.ch = 4;
        assert_eq!(shakes_at(&mut p, &mut anm, true, 0, sys), [[50, 4, 1, 0]]);
        assert!(shakes_at(&mut p, &mut anm, true, 21, sys).is_empty());
    }

    // 14 §2.1: start angles are a running f32 sum; the ±π/60 spin wraps into [−π, π].
    #[test]
    fn reimu_orb_angles() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(0);
        p.bomb.duration = 200;
        let b = Bf {
            t: 0,
            adv: true,
            ls: false,
            gs: 1.0,
        };
        p.bomb_reimu(&mut anm, b, sys);
        let mut a = -PI;
        let mut differs = 0;
        for (i, obj) in p.bomb.objs.iter().take(16).enumerate() {
            let d = if i % 2 == 0 { -PI / 60.0 } else { PI / 60.0 };
            assert_eq!(obj.angle, spriteengine::wrap_add(a, d), "orb {i}");
            differs += u32::from(a != -PI + i as f32 * PI / 8.0);
            a += PI / 8.0;
        }
        assert!(differs > 0);
        assert!(p.bomb.objs[0].angle > 0.0);
    }

    // 14 §2.3 / §2.4: Alice shakes (1: 24, 8, 0) at T = 90 and 150; Alice LS only at T = 180.
    #[test]
    fn alice_shakes() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(7);
        p.bomb.ch = 3;
        p.bomb.duration = 210;
        for (t, n) in [(90, 1), (150, 1)] {
            assert_eq!(
                shakes_at(&mut p, &mut anm, false, t, sys),
                vec![[24, 8, 0, 0]; n]
            );
        }
        p.bomb.duration = 230;
        assert!(shakes_at(&mut p, &mut anm, true, 120, sys).is_empty());
        assert_eq!(shakes_at(&mut p, &mut anm, true, 180, sys), [[24, 8, 0, 0]]);
    }

    // 09 §7: a normal-mode start clears the silhouette (VM bit 17) and the global tint; the end does not tint off.
    #[test]
    fn bomb_start_tint_off() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(4);
        p.vm.flags |= spriteengine::F_COLOR2;
        anm.tint_on = true;
        p.step(&mut anm, &press(unsorted::BOMB), sys);
        assert!(p.bombing && !anm.tint_on && p.vm.flags & spriteengine::F_COLOR2 == 0);
        anm.tint_on = true;
        for _ in 0..200 {
            p.step(&mut anm, &press(0), sys);
        }
        assert!(!p.bombing && anm.tint_on);
    }

    // 14 §2 / §2.2: exact 64/15 and 128/15; the LS impact C circle reuses the freed slot and is moved to the orb.
    #[test]
    fn reimu_ls_impact_follow_write() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        assert_eq!(
            ((64.0f32 / 15.0).to_bits(), (128.0f32 / 15.0).to_bits()),
            (0x4088_8889, 0x4108_8889)
        );
        let (mut p, mut anm) = ready(0);
        p.bomb.ch = 0;
        p.bomb.duration = 200;
        let bf = |t| Bf {
            t,
            adv: true,
            ls: true,
            gs: 1.0,
        };
        p.bomb_reimu_ls(&mut anm, bf(0), sys);
        let old_c = p.bomb.objs[15].carea.unwrap();
        p.bomb.objs[15].f8 = 50.0;
        p.bomb_reimu_ls(&mut anm, bf(145), sys);
        let o = &p.bomb.objs[15];
        assert_eq!((o.state, o.carea), (ObjState::Exploding, None));
        let c = &p.cancel_areas[old_c];
        assert!(c.active && c.dr == 64.0 / 15.0);
        assert_eq!(c.pos, xy(o.pos));
        assert_ne!(c.pos, xy(p.pos));
    }

    #[test]
    fn reimu_bomb_lifecycle() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(4);
        p.step(&mut anm, &press(unsorted::BOMB), sys);
        assert!(p.bombing && p.bomb.duration == 200 && p.state == 3);
        assert_eq!(
            p.bomb.objs[..16]
                .iter()
                .filter(|o| o.state == ObjState::Active)
                .count(),
            16
        );
        assert_eq!(
            p.damage_areas
                .iter()
                .filter(|a| a.active && a.no_spark && a.max == 200)
                .count(),
            16
        );
        for _ in 0..199 {
            p.step(&mut anm, &press(0), sys);
        }
        assert!(p.bombing && p.bomb_active);
        p.step(&mut anm, &press(0), sys);
        assert!(!p.bombing && p.speed_mult == [1.0; 2]);
        assert!(p.bomb.objs[..16].iter().all(|o| o.state == ObjState::Free));
        // 09 §1.1: +0xE2A7C holds through the end frame, drops on the next failed start test.
        assert!(p.bomb_active);
        p.step(&mut anm, &press(0), sys);
        assert!(!p.bomb_active);
    }

    // 09 §1.1: +0xE2A6C drops atop UpdateBombState (so 1 → 0 allows a start in the same call), except on a
    // forced-start call.
    #[test]
    fn bomb_cooldown_decrement() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(4);
        p.bomb_cooldown = 2;
        p.step(&mut anm, &press(unsorted::BOMB), sys);
        assert!(!p.bombing && p.bomb_cooldown == 1);
        p.step(&mut anm, &press(0), sys);
        p.step(&mut anm, &press(unsorted::BOMB), sys);
        assert!(p.bombing && p.bomb_cooldown == 0);
        let (mut p, mut anm) = ready(4);
        p.bomb_cooldown = 5;
        p.forced_bomb = 1;
        p.deathbomb = 1;
        p.step(&mut anm, &press(0), sys);
        assert!(p.bombing && p.bomb_cooldown == 5);
        p.step(&mut anm, &press(0), sys);
        assert_eq!(p.bomb_cooldown, 4);
    }

    // 09 §1.1: the cooldown blocks a normal start, is decremented atop UpdateBombState, but not on a forced start.
    #[test]
    fn bomb_cooldown() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(4);
        p.bomb_cooldown = 2;
        p.update_bomb_state(&mut anm, &press(unsorted::BOMB), &mut None, sys);
        assert!(!p.bombing && p.bomb_cooldown == 1);
        p.update_bomb_state(&mut anm, &press(0), &mut None, sys);
        assert_eq!(p.bomb_cooldown, 0);
        p.update_bomb_state(&mut anm, &press(unsorted::BOMB), &mut None, sys);
        assert!(p.bombing);
        let (mut p, mut anm) = ready(4);
        p.bomb_cooldown = 16;
        p.forced_bomb = 1;
        p.deathbomb = 1;
        p.update_bomb_state(&mut anm, &press(0), &mut None, sys);
        assert!(p.bombing && p.bomb_cooldown == 16);
        // Forced start also bypasses the bombing branch: the running bomb restarts at timer 0.
        p.update_bomb_state(&mut anm, &press(0), &mut None, sys);
        assert!(p.bomb.timer.cur > 0 && p.bomb_cooldown == 15);
        (p.forced_bomb, p.deathbomb) = (1, 1);
        p.update_bomb_state(&mut anm, &press(0), &mut None, sys);
        assert!(p.bombing && p.forced_bomb == 0 && p.bomb_cooldown == 15);
        assert_eq!(p.bomb.timer.cur, 1);
    }

    // 09 §7: the start test reads the held bit, so a bomb held since before the call still starts one.
    #[test]
    fn bomb_start_on_held() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(4);
        let mut held = press(unsorted::BOMB);
        held.tick();
        assert!(!held.pressed(unsorted::BOMB));
        p.update_bomb_state(&mut anm, &held, &mut None, sys);
        assert!(p.bombing && p.stats.bombs == 2.0);
        assert_eq!((p.stats.rec.bombs, p.stats.bombs_used), (1, 1));
    }

    // 09 §7: special mode (bits 7–8) skips the cost block: index 4, no bombs, counters or RNG draws.
    #[test]
    fn special_mode_bomb_is_free() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(4);
        (p.forced_bomb, p.deathbomb, p.last_spell) = (1, 1, 1);
        *sys.flags = F_LAST_SPELL;
        let rng = sys.rng.clone();
        p.start_bomb(&mut anm, true, sys);
        *sys.flags = 0;
        assert_eq!(p.bomb.index, 4);
        assert_eq!(p.stats.bombs, 3.0);
        assert_eq!(
            (
                p.stats.rec.bombs,
                p.stats.rec.last_spells,
                p.stats.bombs_used
            ),
            (0, 0, 0)
        );
        assert_eq!(format!("{:?}", sys.rng), format!("{rng:?}"));
        assert!(p.bombing && p.last_spell == 0 && p.forced_bomb == 0);
    }

    // 09 §7: last-spell bomb with < 2 bombs (or forced) → SetBombs(0), no RNG; 2 bombs → AddBombs(−2), 4 draws.
    // GameManager::AddBombsUsed adds 4 draws either way.
    #[test]
    fn last_spell_bomb_cost() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        for (bombs, forced, left, used, draws) in [
            (1.0, false, 0.0, 1, 4),
            (2.0, false, 0.0, 2, 8),
            (3.0, false, 1.0, 2, 8),
            (3.0, true, 0.0, 3, 4),
        ] {
            let (mut p, mut anm) = ready(4);
            (p.stats.bombs, p.last_spell) = (bombs, 1);
            let t = sys.rng.total;
            p.start_bomb(&mut anm, forced, sys);
            assert_eq!((p.stats.bombs, p.bomb.used), (left, used));
            assert_eq!(sys.rng.total - t, draws);
        }
    }

    // 14 §2.15: a butterfly reaching radius 500 is freed with both areas off; its angle is wrapped.
    #[test]
    fn yuyuko_butterfly_end_areas_off() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(6);
        let bf = |t| Bf {
            t,
            adv: true,
            ls: false,
            gs: 1.0,
        };
        let hit = Hit {
            max: 800,
            ..Hit::every(1)
        };
        let d = p.dc([0.0; 2], 24.0, 0.0, 50, 500, hit);
        let c = p.cancel_circle([0.0; 2], 24.0, 0.0, 500, 6);
        let o = &mut p.bomb.objs[0];
        (o.state, o.v, o.angle, o.f8) =
            (ObjState::Active, [499.0, 2.0, 0.0], PI - 0.001, PI / 240.0);
        (o.darea, o.carea) = (Some(d), Some(c));
        p.bomb_yuyuko(&mut anm, bf(1), sys);
        let o = &p.bomb.objs[0];
        assert_eq!(o.state, ObjState::Free);
        assert!(!p.damage_areas[d].active && !p.cancel_areas[c].active);
        assert_eq!(o.angle, spriteengine::wrap_add(PI - 0.001, PI / 240.0));
        assert!(o.angle < 0.0);
    }

    // 09 §4.5: circle = point test on the enemy centre, `≤ r²`; rectangles overlap the box inclusively.
    #[test]
    fn damage_area_enemy_overlap() {
        let circle = Area {
            pos: [100.0, 100.0],
            r: 10.0,
            ..Area::default()
        };
        assert!(circle.hits_enemy([110.0, 100.0], [64.0, 64.0]));
        assert!(!circle.hits_enemy([111.0, 100.0], [64.0, 64.0]));
        let rect = Area {
            pos: [100.0, 100.0],
            size: [20.0, 40.0],
            ..Area::default()
        };
        assert!(rect.hits_enemy([120.0, 100.0], [20.0, 2.0]));
        assert!(!rect.hits_enemy([120.5, 100.0], [20.0, 2.0]));
        assert!(rect.hits_enemy([100.0, 125.0], [2.0, 10.0]));
        let rot = Area {
            rot: FRAC_PI_2,
            ..rect
        };
        assert!(rot.hits_enemy([120.0, 100.0], [2.0, 2.0]));
        assert!(
            rect.hits_enemy([100.0, 112.0], [2.0, 2.0])
                && !rot.hits_enemy([100.0, 112.0], [2.0, 2.0])
        );
    }

    #[test]
    fn tint_ramp() {
        let (mut p, mut anm) = ready(4);
        p.bomb.duration = 200;
        p.bomb.timer.set(30);
        p.tint(&mut anm, TINT);
        assert_eq!(anm.stage_tint, Some(0x8060_6060));
        assert!(anm.bomb_drew && !anm.tint_on);
        p.bomb.timer.set(100);
        p.tint(&mut anm, TINT_LS);
        assert_eq!(anm.stage_tint, Some(0x8040_4098));
        anm.stage_tint = None;
        p.tint(&mut anm, TINT_LS);
        assert_eq!(anm.stage_tint, Some(0x8020_20D0));
        anm.stage_tint = None;
        p.bomb.timer.set(170);
        p.tint(&mut anm, TINT_REMILIA_LS);
        assert_eq!(anm.stage_tint, Some(0x80B8_4040));
    }

    #[test]
    fn youmu_dash_and_return() {
        let mut ts = crate::app::TestSys::default();
        let sys = &mut ts.sys();
        let (mut p, mut anm) = ready(10);
        let start = p.pos;
        p.step(&mut anm, &press(unsorted::BOMB), sys);
        for _ in 0..70 {
            p.step(&mut anm, &press(0), sys);
        }
        assert_eq!(p.pos[1], 32.0);
        for _ in 0..80 {
            p.step(&mut anm, &press(0), sys);
        }
        assert!((p.pos[1] - start[1]).abs() < 1.0 && p.speed_mult == [1.0; 2]);
    }
}
