//! Fixed Xbox-layout gamepad mapping matching th06-rs / th07-rs.

use crate::core::input::*;

// Canonical physical button bits: 0–15 = button order (South, East, West, North, LB, RB, LT, RT, Select, Start, L3,
// R3, D-pad up / down / left / right), 16–21 = axes used as buttons.
pub const DPAD_UP: usize = 12;
pub const DPAD_DOWN: usize = 13;
pub const DPAD_LEFT: usize = 14;
pub const DPAD_RIGHT: usize = 15;

// One poll of physical input `phys` and stick `axis` (±1000, y down-positive): A shoots, B bombs, RB focuses,
// Start pauses/confirms, X skips dialogue, the stick and D-pad move.
pub fn map(phys: u32, axis: [i32; 2]) -> (PadState, u16) {
    let down = |b: usize| phys >> b & 1 != 0;
    let dir = |neg, pos, v| match (down(neg), down(pos)) {
        (true, false) => -1000,
        (false, true) => 1000,
        _ => v,
    };
    let axis = [
        dir(DPAD_LEFT, DPAD_RIGHT, axis[0]),
        dir(DPAD_UP, DPAD_DOWN, axis[1]),
    ];
    let mut word = 0;
    for (bit, action) in [
        (0, SHOT),
        (1, BOMB),
        (2, SKIP),
        (5, FOCUS),
        (9, PAUSE),
    ] {
        if down(bit) {
            word |= action;
        }
    }
    (PadState { buttons: 0, axis }, word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xbox_layout_maps_buttons_and_dpad() {
        let bits = |phys, axis| {
            let (pad, word) = map(phys, axis);
            crate::core::input::joystick_bits(&crate::core::config::Config::default(), &pad, &mut 0) | word
        };
        assert_eq!(bits(1 << 0, [0, 0]), SHOT);
        assert_eq!(bits(1 << 1, [0, 0]), BOMB);
        assert_eq!(bits(1 << 5, [0, 0]), FOCUS);
        assert_eq!(bits(1 << 9, [0, 0]), PAUSE);
        assert_eq!(bits(1 << 2, [0, 0]), SKIP);
        assert_eq!(bits(1 << 3 | 1 << 4, [0, 0]), 0);
        assert_eq!(bits(0, [1000, -1000]), RIGHT | UP);
        let (pad, _) = map(1 << DPAD_LEFT, [0, 0]);
        assert_eq!(pad.axis, [-1000, 0]);
    }
}
