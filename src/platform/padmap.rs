//! Fixed Xbox-layout gamepad mapping matching th06-rs / th07-rs.
//!
//! Linux joystick buttons are translated to the virtual DirectInput button indexes stored in the
//! original `th08.cfg` pad fields, so the in-game Key Config and ShotSlow work as in the original.

use crate::core::input::PadState;

// Canonical physical button bits of the Linux reader: 0–15 = button order (South, East, West, North, LB,
// RB, LT, RT, Select, Start, L3, R3, D-pad up / down / left / right).
pub const DPAD_UP: usize = 12;
pub const DPAD_DOWN: usize = 13;
pub const DPAD_LEFT: usize = 14;
pub const DPAD_RIGHT: usize = 15;

// Virtual `th08.cfg` button index for canonical physical button `code` on a semantic gamepad.
// The default pad fields [Shot 0, Bomb 1, Focus 2, Pause 4, Skip 3] then give the Xbox layout
// A = Shot, B = Bomb, RB = Focus, Start = Pause, X = Skip. Unused buttons keep distinct indexes.
fn virtual_button(code: usize) -> Option<usize> {
    Some(match code {
        0 => 0,  // South / A -> Shot
        1 => 1,  // East / B -> Bomb
        2 => 3,  // West / X -> Skip
        3 => 5,  // North / Y
        4 => 6,  // LB
        5 => 2,  // RB -> Focus
        6 => 7,  // LT
        7 => 8,  // RT
        8 => 9,  // Select
        9 => 4,  // Start -> Pause
        10 => 10, // L3
        11 => 11, // R3
        _ => return None, // D-pad button bits steer the axes instead of occupying cfg.pad fields
    })
}

// One poll of physical input: `phys` is the canonical semantic button mask when `semantic` is set,
// else the raw Linux joydev button mask; `axis` is the already merged stick/D-pad axis (±1000, y
// down-positive). The result is the raw pad state core maps through `th08.cfg`'s pad fields.
pub fn map(phys: u32, axis: [i32; 2], semantic: bool) -> PadState {
    let buttons = if semantic {
        (0..32).filter(|&code| phys >> code & 1 != 0).fold(0, |b, code| {
            virtual_button(code).map_or(b, |v| b | 1 << v)
        })
    } else {
        phys & 0xFFFF
    };
    PadState { buttons, axis }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::input::*;

    #[test]
    fn xbox_layout_maps_buttons_and_dpad() {
        let bits = |phys, axis| {
            let pad = map(phys, axis, true);
            crate::core::input::joystick_bits(&crate::core::config::Config::default(), &pad, &mut 0)
        };
        let b = |code| 1u32 << code;
        assert_eq!(bits(b(0), [0, 0]), SHOT); // A
        assert_eq!(bits(b(1), [0, 0]), BOMB); // B
        assert_eq!(bits(b(5), [0, 0]), FOCUS); // RB
        assert_eq!(bits(b(9), [0, 0]), PAUSE); // Start
        assert_eq!(bits(b(2), [0, 0]), SKIP); // X
        assert_eq!(bits(b(3) | b(4), [0, 0]), 0); // Y, LB
        assert_eq!(bits(0, [1000, -1000]), RIGHT | UP);
        // D-pad button bits are not cfg.pad buttons; the stick axes steer.
        assert_eq!(bits(b(DPAD_LEFT), [0, 0]), 0);
    }

    #[test]
    fn raw_buttons_pass_through_unchanged() {
        let pad = map(0b1_0101, [0, 0], false);
        assert_eq!(pad.buttons, 0b1_0101);
        let cfg = crate::core::config::Config {
            pad: [0, 1, 2, 3, 4, 5, 6, 7, 8],
            ..Default::default()
        };
        let mut c = 0;
        let word = crate::core::input::joystick_bits(&cfg, &pad, &mut c);
        assert_eq!(word, SHOT | FOCUS | UP);
    }
}
