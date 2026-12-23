#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Cirno-Labs/th08 `src/bomb_yukari.cpp` unit: Yukari bombs.

use crate::bomb::*;
use crate::player::Player;

impl Player {
    // 14 §2.13 / §2.14 Yukari 0x410C40 / 0x410FE0: boundary rings (effects 0x24 / 0x25) and expanding circles.
    pub(crate) fn bomb_yukari(&mut self, anm: &mut SpriteEngine, b: Bf, sys: &mut Sys) {
        let ls = b.ls;
        let p = self.pos;
        if Self::at(b, 0) {
            sys.sound.queue_sound(0xD);
            if ls {
                self.bomb.objs[0].pos = p;
                for (i, s) in [(0, 0x15), (1, 0x16)] {
                    anm.set_script(sys.rng, &mut self.bomb.vms[i], ANM_SLOT, s);
                }
            }
        }
        for (k, at) in [0, 10, 20, 30].into_iter().enumerate() {
            if !Self::at(b, at) {
                continue;
            }
            let life = if ls { [100, 40, 100, 100][k] } else { 40 };
            self.cancel_circle(xy(p), 100.0, 1.0, life, 6);
            self.dc(xy(p), 100.0, 1.0, 70, 40, Hit::every(5));
            let at_pos = if ls || k == 0 { self.bomb.origin } else { p };
            let kind = if ls { 0x25 } else { 0x24 };
            let f = FxEnv {
                param: [BOUNDARY_ANGLES[k], 1.0, 4.0],
                ..FxEnv::new(kind, at_pos, WHITE)
            };
            let i = sys.fx.spawn_reserved_with_velocity(anm, sys.rng, f, 4 + k);
            // Quirk kept: the init re-spawns the slot as type 0x23, so slot 4 runs script 88 even for 0x25.
            let script = if k == 0 {
                88
            } else if ls {
                0x5C + k
            } else {
                0x58 + k
            };
            anm.set_script(sys.rng, &mut sys.fx[i].vm, effect::SCRIPT_SLOT, script);
            // The re-spawn writes colour 0xFFFFFFFF after its SetScript and slot 4 gets no second script
            // start, so it draws white (script 88's t = 0 `color` is overwritten); slots 5–7 keep their scripts' colour.
            if k == 0 {
                sys.fx[i].vm.color = WHITE.to_bgra();
            }
        }
        if ls {
            for vm in self.bomb.vms[..2].iter_mut().filter(|v| v.script.is_some()) {
                vm.run(anm, sys.rng);
            }
        }
    }

}
