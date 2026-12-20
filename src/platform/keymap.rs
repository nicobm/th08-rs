//! Fixed keyboard mapping over the original Input_Poll DIK table (11 §7, 0x43D970): WASD + JKLI plus the classic
//! arrow / Z / X / Shift / Ctrl bindings, matching th06-rs and th07-rs.

use crate::core::input::*;
use winit::keyboard::KeyCode;

pub fn table() -> &'static [(KeyCode, u16)] {
    &[
        (KeyCode::KeyW, UP),
        (KeyCode::ArrowUp, UP),
        (KeyCode::Numpad8, UP),
        (KeyCode::KeyS, DOWN | KEY_S),
        (KeyCode::ArrowDown, DOWN),
        (KeyCode::Numpad2, DOWN),
        (KeyCode::KeyA, LEFT),
        (KeyCode::ArrowLeft, LEFT),
        (KeyCode::Numpad4, LEFT),
        (KeyCode::KeyD, RIGHT | KEY_D),
        (KeyCode::ArrowRight, RIGHT),
        (KeyCode::Numpad6, RIGHT),
        (KeyCode::KeyJ, SHOT),
        (KeyCode::KeyZ, SHOT),
        (KeyCode::KeyK, BOMB),
        (KeyCode::KeyX, BOMB),
        (KeyCode::KeyL, FOCUS),
        (KeyCode::ShiftLeft, FOCUS),
        (KeyCode::ShiftRight, FOCUS),
        (KeyCode::Escape, PAUSE),
        (KeyCode::KeyI, SKIP),
        (KeyCode::ControlLeft, SKIP),
        (KeyCode::ControlRight, SKIP),
        (KeyCode::Enter, ENTER),
        (KeyCode::KeyQ, KEY_Q),
        (KeyCode::KeyR, KEY_R),
        (KeyCode::Numpad7, UP | LEFT),
        (KeyCode::Numpad9, UP | RIGHT),
        (KeyCode::Numpad1, DOWN | LEFT),
        (KeyCode::Numpad3, DOWN | RIGHT),
        (KeyCode::Home, KEY_HOME),
        (KeyCode::KeyP, KEY_HOME),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_include_wasd_jkli_and_classic() {
        let t = table();
        let bits = |k| t.iter().find(|e| e.0 == k).map_or(0, |e| e.1);
        assert_eq!(bits(KeyCode::KeyW), UP);
        assert_eq!(bits(KeyCode::KeyS), DOWN | KEY_S);
        assert_eq!(bits(KeyCode::KeyA), LEFT);
        assert_eq!(bits(KeyCode::KeyD), RIGHT | KEY_D);
        assert_eq!(bits(KeyCode::KeyJ), SHOT);
        assert_eq!(bits(KeyCode::KeyK), BOMB);
        assert_eq!(bits(KeyCode::KeyL), FOCUS);
        assert_eq!(bits(KeyCode::KeyI), SKIP);
        assert_eq!(bits(KeyCode::ArrowUp), UP);
        assert_eq!(bits(KeyCode::KeyZ), SHOT);
        assert_eq!(bits(KeyCode::KeyX), BOMB);
        assert_eq!(bits(KeyCode::ShiftLeft), FOCUS);
    }
}
