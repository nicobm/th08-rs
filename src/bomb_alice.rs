#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_alice.cpp` unit: Alice bombs.

use crate::bomb::*;
use crate::player::Player;
use std::f32::consts::*;

impl Player {
    // 14 §2.3 / §2.4 Alice 0x40D430 / 0x40D970: the doll is option 0.
    pub(crate) fn bomb_alice(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let ls = b.ls;
        let centre = [192.0, 224.0, 0.0];
        if Self::at(b, 0) {
            sys.sound.queue_sound(0xD);
            if ls {
                self.bomb.start = self.pos;
            } else {
                self.bomb.start = self.options[0].pos;
                sys.sound.queue_sound(6);
            }
        }
        let s = self.bomb.start;
        let doll = &mut self.options[0];
        // T < 60: doll pos = S + (centre − S)·(T/60)², spin −π/10, one-frame C/D r 32.
        if b.t < 60 {
            let x = b.t as f32 / 60.0;
            let f = x * x;
            doll.pos = [
                s[0] + (centre[0] - s[0]) * f,
                s[1] + (centre[1] - s[1]) * f,
                0.0,
            ];
            doll.vm.rotation[2] -= PI / 10.0;
            doll.vm.flags |= spriteengine::F_ROT_DIRTY;
            let q = xy(doll.pos);
            self.cancel_circle(q, 32.0, 0.0, 0, 6);
            self.dc(q, 32.0, 0.0, 40, 0, Hit::every(1));
        } else {
            doll.vm.rotation[2] = 0.0;
            doll.vm.flags |= spriteengine::F_ROT_DIRTY;
            doll.pos = centre;
        }
        let doll = &mut self.options[0];
        if b.t >= if ls { 128 } else { 150 } {
            doll.vm.color[spriteengine::A] = 0;
        }
        let q = doll.pos;
        if b.adv && (60..=76).contains(&b.t) && b.t % 4 == 0 {
            spawn(anm, sys, 0x28, q, 1, DOLL_FLASH[table_index(b.t - 60) / 4]);
        }
        let (blast, oct0, end) = if ls { (120, 130, 180) } else { (90, 100, 150) };
        if Self::at(b, blast) {
            sys.sound.queue_sound(0xF);
            for k in [0x2A, 0x2B, 0x2C] {
                spawn(anm, sys, k, q, 1, WHITE);
            }
            if ls {
                for (p, c) in DOLL_LS_CORNERS {
                    spawn(anm, sys, 0x2D, [p[0], p[1], 0.0], 1, c);
                }
            }
            let c = self.cancel_circle(xy(q), 1.0, 5.0, 110, 6);
            let _ = c;
            self.dc(xy(q), 1.0, 5.0, 70, 110, Hit::every(5));
            if !ls {
                shake(24, 8, 0, sys);
                flash(8, 1, ALICE_FLASH, sys);
            }
        }
        if b.adv && (oct0..oct0 + 40).contains(&b.t) && (b.t - oct0) % 10 == 0 {
            spawn(
                anm,
                sys,
                0x2D,
                q,
                1,
                DOLL_OCTAGON[table_index((b.t - oct0) / 10)],
            );
        }
        if Self::at(b, end) {
            flash(8, 1, if ls { WHITE } else { ALICE_FLASH }, sys);
            shake(24, 8, 0, sys);
            sys.sound.queue_sound(0x19);
        }
        if Self::at(b, self.bomb.duration - 1) {
            self.options[0].state = 1;
            self.options[0].timer.set(0);
        }
    }

}
