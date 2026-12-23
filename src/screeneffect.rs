#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Screen effects (`ScreenEffect::StartEffect` 0x45B8B0): types, calc/draw nodes and node registration.

use crate::spritedraw::SpriteEngine;
use crate::spriteengine::Timer;
use crate::app::Ctx;
use crate::chain::task::{self, Chain, Ret, Task};
use crate::effect::EffectManager;
use anyhow::Result;

pub(crate) fn screen_fx(kind: u8, p0: i32, p1: i32, p2: i32, p3: i32) -> ScreenEffect {
    ScreenEffect {
        kind,
        p: [p0, p1, p2, p3],
        // Draw prio 0x15: every code call passes it except the loading darken (1).
        prio: 0x15,
        // ScreenEffect::StartEffect 0x45B8B0 zero-fills the object: a draw before the first calc shows alpha 0
        // ("Initial alpha").
        alpha: 0.0,
        release: false,
        loading: false,
        timer: Timer::default(),
        done: false,
        nodes: 0,
    }
}


// --- screen effects (`ScreenEffect::StartEffect`) ---

// "ScreenInf" 0x34 bytes.
#[derive(Clone, Copy, Debug)]
pub struct ScreenEffect {
    // +0 type, +0x14.. p0–p3.
    pub kind: u8,
    pub p: [i32; 4],
    pub prio: u16,
    // +0x10 current alpha.
    pub(crate) alpha: f32,
    // +0x24 release flag.
    release: bool,
    // Port-only: this is the loading overlay.
    loading: bool,
    // +0x28.
    pub(crate) timer: Timer,
    // Port-only: calc returned 0, the draw node removes itself.
    pub(crate) done: bool,
    // Port-only: linked chain nodes; the pool slot is freed when the last one is removed.
    nodes: u8,
}

// Live globals a screen-effect calc reads: GameFlags, freeze byte 0x160F534, 0x18B8A2C, pause / game over,
// gameplay frame counter 0x164D2C8.
#[derive(Clone, Copy, Default)]
pub struct ScreenEnv {
    pub flags: u32,
    pub timer_pause: i32,
    pub load_frames: i32,
    pub paused: bool,
    pub frame_counter: u32,
}

impl ScreenEnv {
    pub fn of(ctx: &Ctx) -> Self {
        ScreenEnv {
            flags: ctx.w.game.flags,
            timer_pause: ctx.w.timer_pause,
            load_frames: ctx.w.load_frames,
            paused: ctx.w.game.paused != 0 || ctx.w.game.game_over != 0,
            frame_counter: ctx.w.game.frame_counter,
        }
    }
}

// 0x4489CA(0) `App::StartLoadingScreenEffect`: the loading darken overlay (type 5, 60 frames, black, draw prio 1), released when
// loading ends. Called from an on-register callback inside the App calc (prio 0), so it is linked at once.
pub fn loading_overlay(ctx: &mut Ctx) {
    ctx.w.effects.loading_release = false;
    link(
        ctx,
        ScreenEffect {
            prio: 1,
            loading: true,
            ..screen_fx(5, 60, 0, 0, 0)
        },
    );
}

impl EffectManager {
    // 0x45C160 from App::FinishLoadingSprites / App::StopLoadingSprites.
    pub fn release_loading_overlay(&mut self) {
        self.loading_release = true;
    }

    // Queues a screen effect; registered after the calc pass (calc prio 3, draw at `prio`). Only valid for callers that
    // run after calc prio 3: their effect's first calc is the next frame either way.
    pub fn screen(&mut self, kind: u8, p0: i32, p1: i32, p2: i32, p3: i32, prio: u16) {
        self.screen.push(ScreenEffect {
            prio,
            ..screen_fx(kind, p0, p1, p2, p3)
        });
    }

    // Test-only: drain the pending screen effects as (type, p0–p3).
    #[cfg(test)]
    pub fn take_screen(&mut self) -> Vec<(u8, [i32; 4])> {
        std::mem::take(&mut self.screen)
            .into_iter()
            .map(|s| (s.kind, s.p))
            .collect()
    }
}

pub const SCREEN_CALC_PRIO: u16 = 3;

// ScreenEffect::StartEffect from a calc node below prio 3 (`GameManager::OnUpdate`): the nodes are linked at once, so the first
// calc runs in the same frame.
pub fn screen_now(ctx: &mut Ctx, kind: u8, p0: i32, p1: i32, p2: i32, p3: i32, prio: u16) {
    link(
        ctx,
        ScreenEffect {
            prio,
            ..screen_fx(kind, p0, p1, p2, p3)
        },
    );
}

pub fn register_pending(ctx: &mut Ctx) {
    for slot in ctx.w.effects.alloc_pending() {
        link_slot(ctx, slot);
    }
}

// Chain::AddToCalcChain (prio 3) + AddDraw: the effect goes into a free pool slot, its nodes forward to it.
fn link(ctx: &mut Ctx, s: ScreenEffect) {
    let slot = ctx.w.effects.alloc_screen(s);
    link_slot(ctx, slot);
}

fn link_slot(ctx: &mut Ctx, slot: usize) {
    let prio = ctx.w.effects.screen_fx[slot].map_or(0, |s| s.prio);
    let t = crate::chain::Node::Screen { slot };
    if task::add(ctx, Chain::Calc, SCREEN_CALC_PRIO, 0, t).is_ok() {
        let _ = task::add(ctx, Chain::Draw, prio, 0, t);
    }
}

impl EffectManager {
    // First free pool slot (else a new one); the slot number has no effect on chain order.
    pub fn alloc_screen(&mut self, mut s: ScreenEffect) -> usize {
        s.timer.set(0);
        let slot = self
            .screen_fx
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                self.screen_fx.push(None);
                self.screen_fx.len() - 1
            });
        self.screen_fx[slot] = Some(s);
        slot
    }

    // The queued screen effects moved into pool slots, in queue order (`register_pending`).
    pub fn alloc_pending(&mut self) -> Vec<usize> {
        let list = std::mem::take(&mut self.screen);
        list.into_iter().map(|s| self.alloc_screen(s)).collect()
    }

    // The screen-effect calc node of `slot`; Remove also lets its draw node remove itself.
    pub fn screen_calc(
        &mut self,
        slot: usize,
        anm: &mut SpriteEngine,
        rng: &mut crate::rng::Rng,
        env: ScreenEnv,
    ) -> Ret {
        let Some(mut s) = self.screen_fx[slot] else {
            return Ret::Remove;
        };
        let r = s.step(anm, rng, env, &mut self.loading_release);
        s.done = r == Ret::Remove;
        self.screen_fx[slot] = Some(s);
        r
    }
}

// A screen effect's calc + draw nodes; the state is `ctx.w.effects.screen_fx[slot]`.
pub struct ScreenTask {
    pub(crate) slot: usize,
}

impl Task<Ctx> for ScreenTask {
    fn on_register(&mut self, ctx: &mut Ctx, _: Chain, _: u8) -> Result<()> {
        if let Some(s) = &mut ctx.w.effects.screen_fx[self.slot] {
            s.nodes += 1;
        }
        Ok(())
    }

    fn on_remove(&mut self, ctx: &mut Ctx, _: Chain, _: u8) {
        let e = &mut ctx.w.effects.screen_fx[self.slot];
        if let Some(s) = e {
            s.nodes -= 1;
            if s.nodes == 0 {
                *e = None;
            }
        }
    }

    // Calc returning 0 removes the whole effect, draw node included.
    fn calc(&mut self, ctx: &mut Ctx, _: u8) -> Ret {
        let env = ScreenEnv::of(ctx);
        ctx.w
            .effects
            .screen_calc(self.slot, &mut ctx.w.anm, &mut ctx.w.rng, env)
    }

    fn draw_step(&mut self, ctx: &mut Ctx, _: u8) -> Ret {
        match ctx.w.effects.screen_fx[self.slot] {
            Some(s) if !s.done => Ret::Next,
            _ => Ret::Remove,
        }
    }
}

impl ScreenEffect {
    // Test-only: (type, timer), alpha and p1 as raw bits.
    #[cfg(test)]
    pub fn trace(&self) -> [u64; 3] {
        [
            u64::from(self.kind) << 32 | u64::from(self.timer.cur.cast_unsigned()),
            u64::from(self.alpha.to_bits()),
            u64::from(self.p[1].cast_unsigned()),
        ]
    }

    // Offsets x then y, each one of {0, +a, −a} by Rng::GetRandomU32InRange(3): 2 RNG draws per frame.
    fn shake(anm: &mut SpriteEngine, rng: &mut crate::rng::Rng, a: f32) {
        let mut pick = || match rng.get_random_u32_in_range(3) {
            0 => 0.0,
            1 => a,
            _ => -a,
        };
        let x = pick();
        let y = pick();
        anm.screen_offset = [x, y];
    }

    // Shakes 1 / 7 hold (no tick, no RNG) while GameFlags bit 10 or the freeze byte 0x160F534 is set; both read live.
    pub(crate) fn frozen(flags: u32, timer_pause: i32) -> bool {
        flags & crate::gamemanager::F_DEATH != 0 || timer_pause != 0
    }
}

impl ScreenEffect {
    // Per-type calc: alpha / amplitude from Timer::AsFloat (cur + frac), end / range tests on the integer cur.
    pub(crate) fn step(
        &mut self,
        anm: &mut SpriteEngine,
        rng: &mut crate::rng::Rng,
        env: ScreenEnv,
        loading_release: &mut bool,
    ) -> Ret {
        let t = self.timer.cur;
        let tf = self.timer.get_f();
        let gs = anm.speed;
        let [p0, p1, p2, p3] = self.p;
        let dur = p0.max(1);
        match self.kind {
            0 => {
                let a = (255.0 - tf * 255.0 / f64::from(dur)).trunc();
                self.alpha = (if a > 0.0 { a } else { 0.0 }) as f32;
                if t >= dur {
                    return Ret::Remove;
                }
            }
            // 0x45BDC0: frozen → hold; 0x18B8A2C ≠ 0 → removed; else tick first, then end test, then a and 2 draws.
            1 => {
                if Self::frozen(env.flags, env.timer_pause) {
                    return Ret::Next;
                }
                if env.load_frames != 0 {
                    return Ret::Remove;
                }
                self.timer.tick(gs);
                let t = self.timer.cur;
                if t >= dur {
                    return Ret::Remove;
                }
                let a = (f64::from(p1) + self.timer.get_f() * f64::from(p2 - p1) / f64::from(dur))
                    as f32;
                Self::shake(anm, rng, a);
                return Ret::Next;
            }
            // 0x45B760 (type 4 "as 2"): 0x18B8A2C ≠ 0 → removed before anything else.
            2 | 4 => {
                if env.load_frames != 0 {
                    return Ret::Remove;
                }
                let a = (tf * 255.0 / f64::from(dur)).trunc();
                self.alpha = (if a > 0.0 { a } else { 0.0 }) as f32;
                if t >= dur {
                    return Ret::Remove;
                }
                if env.paused {
                    return Ret::Next;
                }
            }
            // 0x45BC90 (type 3): 0x18B8A2C ≠ 0 → removed before anything else.
            3 => {
                if env.load_frames != 0 {
                    return Ret::Remove;
                }
                let a = (p2.cast_unsigned() >> 24).cast_signed();
                // cur < dur → A − ftol(A·t/dur) (≥ 0), else 0.
                self.alpha = if t < dur {
                    (a - (tf * f64::from(a) / f64::from(dur)).trunc() as i32).max(0) as f32
                } else {
                    0.0
                };
                if t >= dur {
                    self.p[1] -= 1;
                    if self.p[1] <= 0 {
                        return Ret::Remove;
                    }
                    // The common tick also runs on the reset call: t = 0 (alpha A) is drawn only on the first repeat.
                    self.timer.set(0);
                }
            }
            5 | 6 => {
                if self.loading && !self.release && std::mem::take(loading_release) {
                    self.release = true;
                    self.timer.set(0);
                }
                let t = self.timer.cur;
                if self.release {
                    if t > 8 {
                        return Ret::Remove;
                    }
                    self.alpha = (128 - (self.timer.get_f() * 128.0 / 8.0).trunc() as i32) as f32;
                } else if t <= dur {
                    self.alpha = (self.timer.get_f() * 128.0 / f64::from(dur)).trunc() as f32;
                }
            }
            // 0x45BF10: frozen → hold; gameplay frame counter 0x164D2C8 < 2 → removed (no 0x18B8A2C test); else
            // tick first, then end test, then the 2 draws.
            7 => {
                if Self::frozen(env.flags, env.timer_pause) {
                    return Ret::Next;
                }
                if env.frame_counter < 2 {
                    return Ret::Remove;
                }
                self.timer.tick(gs);
                let t = self.timer.cur;
                let (amp, i, h, o) = (p0 as f32, p1.max(1), p2, p3.max(1));
                if t >= i + h + o {
                    return Ret::Remove;
                }
                let tf = self.timer.get_f();
                let env = if t < i {
                    (tf / f64::from(i)) as f32
                } else if t < i + h {
                    1.0
                } else {
                    ((f64::from(i + h + o) - tf) / f64::from(o)) as f32
                };
                Self::shake(anm, rng, amp * env);
                return Ret::Next;
            }
            _ => return Ret::Remove,
        }
        self.timer.tick(gs);
        Ret::Next
    }
}

