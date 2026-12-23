#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_remilia.cpp` unit: Remilia bombs.

use crate::bomb::*;
use crate::player::Player;

impl Player {
    // 14 §2.9 / §2.10 Remilia 0x40EE10 / 0x40F570: the bats are the 4 options (anchors moved).
    // No damage areas: ply02as.sht levels 6/7 do the damage (09 §2.1).
    pub(crate) fn bomb_remilia(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let p = self.pos;
        let targets = [
            [p[0] - 32.0, p[1]],
            [p[0], p[1] - 32.0],
            [p[0], p[1] + 32.0],
            [p[0] + 32.0, p[1]],
        ];
        if Self::at(b, 0) {
            sys.sound.queue_sound(0xD);
            for (o, opt) in self.bomb.objs[..4].iter_mut().zip(&self.options) {
                o.centre = opt.anchor;
            }
            sys.sound.queue_sound(6);
            self.bomb.n = 0;
            self.speed_mult = [0.0; 2];
        }
        if b.t < 60 {
            let x = b.t as f32 / 60.0;
            let f = x * x;
            for (k, a) in targets.iter().enumerate() {
                let s = self.bomb.objs[k].centre;
                self.options[k].anchor = [s[0] + (a[0] - s[0]) * f, s[1] + (a[1] - s[1]) * f, 0.0];
            }
            return;
        }
        if Self::at(b, 60) {
            self.speed_mult = [if b.ls { 3.0 } else { 2.0 }; 2];
            for o in &mut self.options {
                o.vm.pending_interrupt = 2;
            }
        }
        for (o, t) in self.options.iter_mut().zip(targets) {
            o.anchor = [t[0], t[1], 0.0];
        }
        self.cancel_circle(xy(p), 96.0, 0.0, 0, 6);
        if b.adv && b.t % 10 == 0 {
            let n = self.bomb.n;
            let amp = sys.rng.get_random_f32_zero_to_one() * 128.0;
            let width = Some((64.0, if b.ls { 128.0 } else { 64.0 }));
            let ring = SparkRing {
                n,
                waves: 4,
                width,
                end: [192.0, amp, 0.0],
                alt: false,
            };
            self.spark_ring(anm, ring, sys);
            self.bomb.n += 1;
        }
        // While shooting (shot timer ≥ 5): a cross of two cancel rects, life 0.
        if self.shot_timer.cur >= 5 {
            self.cancel_rect(xy(p), [96.0, 800.0], 6, 0);
            self.cancel_rect(xy(p), [800.0, 96.0], 6, 0);
        }
        if Self::at(b, self.bomb.duration - 1) {
            for o in &mut self.options {
                o.state = 1;
                o.timer.set(0);
            }
        }
    }

}
