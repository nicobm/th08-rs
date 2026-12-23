#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_yuyuko.cpp` unit: Yuyuko bombs.

use crate::bomb::*;
use crate::player::Player;
use std::f32::consts::*;

impl Player {
    // 14 §2.15 / §2.16 Yuyuko 0x413140 / 0x413990: butterflies.
    pub(crate) fn bomb_yuyuko(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let p = self.pos;
        if Self::at(b, 0) {
            self.bomb
                .objs
                .iter_mut()
                .for_each(|o| o.state = ObjState::Free);
            for (g, &(script, w, dr)) in YUYUKO_GROUPS.iter().enumerate() {
                for i in 0..16 {
                    let hit = Hit {
                        max: 800,
                        ..Hit::every(1)
                    };
                    let d = self.dc(xy(p), 24.0, 0.0, 50, 500, hit);
                    let c = self.cancel_circle(xy(p), 24.0, 0.0, 500, 6);
                    let o = &mut self.bomb.objs[g * 16 + i];
                    Self::obj_script(anm, sys.rng, o, script);
                    o.angle = i as f32 * PI / 8.0 - PI;
                    (o.centre, o.pos, o.f8, o.state) = (p, p, w, ObjState::Active);
                    o.v = [0.0, dr, 0.0];
                    (o.darea, o.carea) = (Some(d), Some(c));
                }
            }
            self.speed_mult = [0.8; 2];
            spawn(anm, sys, 20, p, 1, WHITE);
            sys.sound.queue_sound(5);
            if b.ls {
                shake(60, 16, 0, sys);
            } else {
                shake(120, 12, 0, sys);
            }
        }
        if b.ls && (60..200).contains(&b.t) && b.adv && b.t % 20 == 0 {
            // Rng::GetRandomF32SignedInRange(π); quirks kept: angle uses the object slot index, the angular speed (f8) is
            // whatever the slot held, SE 0xF is panned at the last examined object.
            let base = sys.rng.get_random_f32_minus_one_to_one() * PI;
            let (mut taken, mut last) = (0, OBJS - 1);
            for k in 0..OBJS {
                last = k;
                if self.bomb.objs[k].state != ObjState::Free {
                    continue;
                }
                let hit = Hit {
                    max: 1200,
                    ..Hit::every(1)
                };
                let d = self.dc(xy(p), 64.0, 0.0, 100, 500, hit);
                let c = self.cancel_circle(xy(p), 64.0, 0.0, 500, 6);
                let o = &mut self.bomb.objs[k];
                Self::obj_script(anm, sys.rng, o, 0x14);
                o.angle = spriteengine::wrap_add(k as f32 * PI / 8.0 + base, 0.0);
                (o.centre, o.pos, o.state) = (p, p, ObjState::Active);
                o.v = [0.0, 8.0, 0.0];
                (o.darea, o.carea) = (Some(d), Some(c));
                taken += 1;
                if taken == 16 {
                    break;
                }
            }
            sys.sound.queue_sound_panned(0xF, self.bomb.objs[last].pos[0]);
            shake(30, 8, 0, sys);
            flash(8, 1, YUYUKO_LS_FLASH, sys);
        }
        for k in 0..OBJS {
            let o = &mut self.bomb.objs[k];
            if o.state == ObjState::Free {
                continue;
            }
            o.v[0] += o.v[1];
            o.angle = spriteengine::wrap_add(o.angle, o.f8);
            let prev = o.pos;
            let d = polar(o.angle, o.v[0]);
            o.pos = [o.centre[0] + d[0], o.centre[1] + d[1], 0.0];
            o.disp = [o.pos[0] - prev[0], o.pos[1] - prev[1], 0.0];
            if o.v[0] < 500.0 {
                self.follow(k);
                if Self::run_obj(anm, sys.rng, &mut self.bomb.objs[k]) {
                    self.bomb.objs[k].state = ObjState::Free;
                    self.areas_off(k);
                }
            } else {
                // Freed and both areas switched off.
                o.state = ObjState::Free;
                self.areas_off(k);
            }
        }
    }
}
