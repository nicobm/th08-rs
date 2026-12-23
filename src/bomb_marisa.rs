#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_marisa.cpp` unit: Marisa bombs.

use crate::bomb::*;
use crate::player::Player;

impl Player {
    // 14 §2.5 / §2.6 Marisa 0x40E3B0 / 0x40E780: five beam VMs in object 0's memory.
    pub(crate) fn bomb_marisa(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let p = self.pos;
        if Self::at(b, 0) {
            if b.ls {
                sys.sound.queue_sound(0xD);
            }
            sys.sound.queue_sound(0x13);
            self.bomb.objs[0].pos = p;
            let base = if b.ls { 0x23 } else { 0x1E };
            for (i, vm) in self.bomb.vms.iter_mut().enumerate() {
                anm.set_script(sys.rng, vm, ANM_SLOT, base + i);
            }
            self.speed_mult = [0.2; 2];
            sys.fx.screen(7, 16, 120, 60, 120, SCREEN_PRIO);
            self.bomb.n = 0;
        }
        // Advanced frames with T % 4 ≠ 0: everything above the player, unrotated, life 0.
        if b.adv && b.t % 4 != 0 {
            let h = p[1];
            self.cancel_rect([192.0, h / 2.0], [384.0, h], 6, 0);
            self.dr([p[0], h / 2.0], [128.0, h], 12, 0, 1, true);
            self.dr(
                [192.0, h / 2.0],
                [384.0, h],
                if b.ls { 7 } else { 6 },
                0,
                1,
                true,
            );
        }
        if b.ls && b.adv && b.t % 10 == 0 {
            let n = self.bomb.n;
            let ring = SparkRing {
                n,
                waves: 0,
                width: Some((32.0, 64.0)),
                end: [128.0, 0.0, 0.0],
                alt: n % 2 == 1,
            };
            self.spark_ring(anm, ring, sys);
            self.bomb.n += 1;
        }
        for vm in &mut self.bomb.vms {
            if vm.script.is_some() {
                vm.run(anm, sys.rng);
            }
        }
    }

    // Ring effect 0x35 in fixed slot 4 + n % 4: radius/amplitude, width, fade, white → red;
    // `alt` = Marisa LS odd n → script 0x5C. `width` None = constant 64 (Remilia's 64 → 64 interpolation).
    pub(crate) fn spark_ring(&mut self, anm: &mut SpriteEngine, s: SparkRing, sys: &mut Sys) {
        let p = self.pos;
        let slot = 4 + table_index(s.n.rem_euclid(4));
        let i = sys
            .fx
            .spawn_reserved_with_velocity(anm, sys.rng, FxEnv::new(0x35, p, WHITE), slot);
        {
            let x = &mut sys.fx[i];
            if s.alt {
                anm.set_script(sys.rng, &mut x.vm, effect::SCRIPT_SLOT, 0x5C);
                x.vm.color = WHITE.to_bgra();
            }
            x.ring.segments = 32;
            x.ring.waves = s.waves as f32;
            x.vm.interp_pos_from(30, 4, [0.0; 3], s.end);
            if let Some((a, b)) = s.width {
                x.vm.interp_scale_from(30, 1, [a, 0.0], [b, 0.0]);
            } else {
                x.vm.scale = [64.0, 0.0];
                x.vm.flags |= spriteengine::F_SCALE_DIRTY;
            }
            x.vm.interp_alpha_from(30, 3, 255, 0);
            x.vm.interp_color_from(30, 0, RGB_WHITE.0, RGB_RED.0);
            x.vm.run(anm, sys.rng);
        }
        sys.sound.queue_sound_panned(0x11, p[0]);
    }

}
