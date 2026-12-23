#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_youmu.cpp` unit: Youmu bombs.

use crate::bomb::*;
use crate::player::Player;

impl Player {
    // 14 §2.11 / §2.12 Youmu 0x411B10 / 0x4123D0: dash down, slashes from the top, dash back.
    pub(crate) fn bomb_youmu(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let ls = b.ls;
        if Self::at(b, 0) {
            sys.sound.queue_sound(0xD);
            self.speed_mult = [0.0; 2];
            self.set_script(anm, sys.rng, 0);
            sys.sound.queue_sound(6);
            self.bomb.start = self.pos;
            self.bomb.dash = [self.pos[0], 416.0, self.pos[2]];
        }
        let (s, pd) = (self.bomb.start, self.bomb.dash);
        if b.t < 40 {
            let x = 1.0 - b.t as f32 / 40.0;
            let f = 1.0 - x * x;
            self.pos[0] = s[0] + (pd[0] - s[0]) * f;
            self.pos[1] = s[1] + (pd[1] - s[1]) * f;
        }
        let colour = if ls { YOUMU_LS_FX } else { YOUMU_FX };
        if Self::at(b, 40) {
            spawn(anm, sys, 0x28, self.pos, 1, colour);
        }
        if Self::at(b, 70) {
            self.pos[1] = 32.0;
            let c = [self.pos[0], 224.0];
            self.cancel_rect(c, [96.0, 448.0], 6, 60);
            if ls {
                self.dr(c, [96.0, 448.0], 500, 0, 1, false);
                self.dr(c, [96.0, 448.0], 100, 60, 5, false);
            } else {
                self.dr(c, [96.0, 448.0], 300, 10, 1, false);
                self.dr(c, [96.0, 448.0], 80, 60, 5, false);
            }
            spawn(anm, sys, 0x30, [c[0], c[1], 0.0], 1, colour);
            flash(8, 1, YOUMU_FLASH, sys);
            sys.sound.queue_sound(0x2A);
        }
        // (T, x offset, damage, flash alpha) per slash pair.
        let pairs: &[(i32, f32, i32, u32)] = if ls {
            &[
                (80, 32.0, 100, 0xCF),
                (90, 64.0, 100, 0xAF),
                (100, 96.0, 80, 0x8F),
                (110, 128.0, 60, 0x6F),
                (120, 160.0, 50, 0x5F),
                (130, 192.0, 40, 0x5F),
            ]
        } else {
            &[
                (80, 32.0, 100, 0xCF),
                (90, 64.0, 100, 0xBF),
                (100, 96.0, 80, 0x8F),
            ]
        };
        for &(at, dx, dmg, a) in pairs {
            if !Self::at(b, at) {
                continue;
            }
            for (sgn, period) in [(-1.0, 2), (1.0, 3)] {
                let c = [self.pos[0] + sgn * dx, 224.0];
                self.cancel_rect(c, [96.0, 448.0], 6, 60);
                self.dr(c, [96.0, 448.0], dmg, 40, period, false);
                spawn(anm, sys, 0x30, [c[0], c[1], 0.0], 1, colour);
            }
            flash(8, 1, D3dColor((a << 24) | RGB_WHITE.0), sys);
        }
        let (q_at, back0) = if ls { (130, 150) } else { (100, 120) };
        if Self::at(b, q_at) {
            self.bomb.back = self.pos;
        }
        // Return dash; the original function exits early here.
        if (back0..back0 + 30).contains(&b.t) {
            let q = self.bomb.back;
            let x = 1.0 - (b.t - back0) as f32 / 30.0;
            let f = 1.0 - x * x;
            self.pos[0] = q[0] + (s[0] - q[0]) * f;
            self.pos[1] = q[1] + (s[1] - q[1]) * f;
            return;
        }
        if Self::at(b, back0 + 30) {
            self.speed_mult = [1.0; 2];
        }
    }

}
