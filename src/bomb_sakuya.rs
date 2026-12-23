#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_sakuya.cpp` unit: Sakuya bombs.

use crate::bomb::*;
use crate::player::Player;
use std::f32::consts::*;

impl Player {
    // 14 §2.7 / §2.8 Sakuya 0x40FCD0 / 0x4103F0: knives k and k + per appear together every second frame.
    pub(crate) fn bomb_sakuya(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let ls = b.ls;
        let p = self.pos;
        let (count, per, window) = if ls { (128, 64, 148) } else { (96, 48, 116) };
        if Self::at(b, 0) {
            self.bomb.objs[..count]
                .iter_mut()
                .for_each(|o| o.state = ObjState::Free);
            self.speed_mult = [0.5; 2];
            self.bomb.fx = spawn(anm, sys, 20, p, 1, WHITE);
            sys.sound.queue_sound(5);
            if ls {
                shake(50, 4, 1, sys);
            }
        }
        if b.t <= 60
            && let Some(i) = self.bomb.fx
        {
            sys.fx.write_pos_unchecked(i, p);
        }
        if (20..window).contains(&b.t) {
            if !ls {
                sys.sound.queue_sound(6);
                shake(120, 4, 1, sys);
            }
            for k in 0..count {
                if !Self::at(b, obj_int(k % per) * 2 + 20) {
                    continue;
                }
                // Quirk kept: an already active knife makes the whole function return for this frame.
                if self.bomb.objs[k].state != ObjState::Free {
                    return;
                }
                let angle = if ls {
                    spriteengine::wrap_add(k as f32 * TAU / 64.0 - PI, 0.0)
                } else {
                    k as f32 * TAU / 96.0 - PI
                };
                let speed = sys.rng.get_random_f32_zero_to_one() + 0.5;
                let accel = sys.rng.get_random_f32_zero_to_one() * 0.1 + 0.03;
                // Quirk kept: Rng::GetRandomU16InRange(1) is always 0, so the spin is always −π/20 (one draw; 3 per knife).
                let spin = if sys.rng.get_random_u16_in_range(1) == 0 {
                    -PI / 20.0
                } else {
                    PI / 20.0
                };
                let d = polar(angle, 24.0);
                let pos = [p[0] + d[0], p[1] + d[1], 0.0];
                let c = self.cancel_circle(xy(pos), 32.0, 0.0, 500, 6);
                let dmg = if ls { 30 } else { 20 };
                let da = self.dc(xy(pos), 32.0, 0.0, dmg, 500, Hit::every(1));
                let o = &mut self.bomb.objs[k];
                Self::obj_script(anm, sys.rng, o, if ls { 0x14 } else { 0x16 });
                (o.state, o.angle, o.fc, o.f8, o.spin, o.pos) =
                    (ObjState::Active, angle, speed, accel, spin, pos);
                o.age.set(0);
                (o.carea, o.darea) = (Some(c), Some(da));
            }
            if ls {
                sys.sound.queue_sound(6);
            }
        }
        let target = self.homing_target();
        for k in 0..count {
            if self.bomb.objs[k].state == ObjState::Free {
                continue;
            }
            let o = &mut self.bomb.objs[k];
            let age = o.age.cur;
            // Ages 30–69 hover and spin; at 70 re-aim at the homing target with speed 14.
            if (30..=69).contains(&age) {
                o.angle += o.spin;
                o.v = [0.0; 3];
            } else {
                if age == 70 && o.age.prev != 70 {
                    if let Some(t) = target {
                        o.angle = crate::core::fmath::atan2_f(t[1] - o.pos[1], t[0] - o.pos[0]);
                    }
                    o.fc = 14.0;
                    if ls {
                        let q = o.pos;
                        spawn(anm, sys, 0x2E, q, 1, WHITE);
                    }
                }
                let o = &mut self.bomb.objs[k];
                o.fc += o.f8;
                let v = polar(o.angle, o.fc);
                o.v = [v[0], v[1], 0.0];
            }
            self.follow(k);
            // First damage dealt (age < 120): hit script, effect 0, areas off and pointers cleared (runs once).
            if age < 120 {
                if self.bomb.objs[k]
                    .darea
                    .is_some_and(|a| self.damage_areas[a].total > 0)
                {
                    let o = &mut self.bomb.objs[k];
                    Self::obj_script(anm, sys.rng, o, if ls { 0x15 } else { 0x17 });
                    let q = o.pos;
                    spawn(anm, sys, 0, q, 1, KNIFE_HIT);
                    self.areas_off(k);
                    sys.sound.queue_sound_panned(0x2B, q[0]);
                    if ls && k % 3 == 0 {
                        flash(2, 1, KNIFE_LS_FLASH, sys);
                    }
                }
            } else {
                self.areas_off(k);
            }
            // Not scaled by gs; knives are never freed before the next bomb.
            let o = &mut self.bomb.objs[k];
            o.pos[0] += o.v[0];
            o.pos[1] += o.v[1];
            Self::run_obj(anm, sys.rng, o);
            o.age.tick(b.gs);
        }
    }

}
