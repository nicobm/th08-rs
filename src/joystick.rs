//! Gamepad backend for `Input_PollJoystick` 0x43D120 (15 §1.1): the first connected gilrs gamepad.
//!
//! gilrs handles hot-plugging and maps standard buttons and axes per controller layout. Its standard button
//! order stands in for the DirectInput indices th08.cfg expects.

use crate::core::input::PadState;
use gilrs::{Axis, Button, EventType, Gilrs};

// Port: gilrs reports standard buttons, not DirectInput indices; this order stands in for rgbButtons[0..16]
// (defaults Shot 0 = south, Bomb 1 = east, Focus 2 = west, Skip 3 = north, Pause 4 = left shoulder).
const BUTTONS: [Button; 16] = {
    use Button::*;
    [
        South,
        East,
        West,
        North,
        LeftTrigger,
        RightTrigger,
        LeftTrigger2,
        RightTrigger2,
        Select,
        Start,
        LeftThumb,
        RightThumb,
        DPadUp,
        DPadDown,
        DPadLeft,
        DPadRight,
    ]
};

// Button index of Select / Back / View: opens the port menu.
pub const MENU_BUTTON: usize = 8;

// Presses kept for `take_presses`.
const MAX_PRESSES: usize = 16;

// Stick deflection (of ±1000) that counts as using the pad.
const IN_USE: i32 = 300;

// Deflection (−1..1) past which an axis bound as a button is down.
const AXIS_BUTTON: f32 = 0.5;

// DIPROP_RANGE ±1000 on every axis (EnumObjects callback 0x445E3D); `v` is a −1..1 deflection.
fn axis_value(v: f32) -> i32 {
    (v.clamp(-1.0, 1.0) * 1000.0) as i32
}

pub struct Joystick {
    gilrs: Option<Gilrs>,
    pub map: crate::platform::padmap::PadMap,
    // Select pressed on a gilrs pad since the last `take_menu`.
    menu: bool,
    // Button indices pressed on a gilrs pad since the last `take_presses` (port menu navigation), oldest first.
    presses: Vec<usize>,
    // Pad input since the last `take_used`.
    used: bool,
}

impl Default for Joystick {
    fn default() -> Self {
        Self::new()
    }
}

impl Joystick {
    pub fn new() -> Self {
        Self {
            gilrs: Gilrs::new().map_err(|e| log::warn!("joystick: {e}")).ok(),
            map: Default::default(),
            menu: false,
            presses: Vec::new(),
            used: false,
        }
    }

    // Drains the gilrs events: hot-plug, the menu button edge, pad use.
    pub fn pump(&mut self) {
        if let Some(g) = &mut self.gilrs {
            while let Some(ev) = g.next_event() {
                match ev.event {
                    EventType::Connected => {
                        log::info!("gamepad connected: {}", g.gamepad(ev.id).name());
                    }
                    EventType::Disconnected => {
                        log::info!("gamepad disconnected: {}", g.gamepad(ev.id).name());
                    }
                    EventType::ButtonPressed(b, _) => {
                        self.used = true;
                        if b == BUTTONS[MENU_BUTTON] {
                            self.menu = true;
                        }
                        if let Some(i) = BUTTONS.iter().position(|&x| x == b)
                            && self.presses.len() < MAX_PRESSES
                        {
                            self.presses.push(i);
                        }
                    }
                    EventType::AxisChanged(_, v, _) if axis_value(v).abs() > IN_USE => {
                        self.used = true;
                    }
                    _ => {}
                }
            }
        }
    }

    // A gilrs Select press since the last call.
    pub fn take_menu(&mut self) -> bool {
        std::mem::take(&mut self.menu)
    }

    // gilrs button presses since the last call (the game never takes them; the queue is bounded).
    pub fn take_presses(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.presses)
    }

    // Pad input since the last call.
    pub fn take_used(&mut self) -> bool {
        self.pump();
        std::mem::take(&mut self.used)
    }

    // Whether the pump needs a periodic call while the game does not poll (port menu): gilrs has no wake-up.
    pub fn needs_pump(&self) -> bool {
        self.gilrs
            .as_ref()
            .is_some_and(|g| g.gamepads().next().is_some())
    }

    // Name of the active device: the first connected gilrs gamepad.
    pub fn active_name(&self) -> Option<String> {
        self.gilrs
            .as_ref()
            .and_then(|g| g.gamepads().next())
            .map(|(_, pad)| pad.name().to_string())
    }

    // Physical input of the first connected gilrs gamepad (`padmap` bits) and its lX/lY.
    pub fn read(&mut self) -> (u32, [i32; 2]) {
        self.pump();
        let Some(g) = &mut self.gilrs else {
            return (0, [0, 0]);
        };
        let Some((_, pad)) = g.gamepads().next() else {
            return (0, [0, 0]);
        };
        use crate::platform::padmap::*;
        let mut phys = BUTTONS
            .iter()
            .enumerate()
            .filter(|(_, b)| pad.is_pressed(**b))
            .fold(0u32, |m, (i, _)| m | 1 << i);
        // Pads without a mapping report the hat and the triggers as axes; gilrs Y is up-positive.
        for (axis, sign, bit) in [
            (Axis::DPadX, -1.0, DPAD_LEFT),
            (Axis::DPadX, 1.0, DPAD_RIGHT),
            (Axis::DPadY, 1.0, DPAD_UP),
            (Axis::DPadY, -1.0, DPAD_DOWN),
            (Axis::LeftZ, 1.0, LEFT_Z),
            (Axis::RightZ, 1.0, RIGHT_Z),
            (Axis::RightStickX, -1.0, RSTICK_LEFT),
            (Axis::RightStickX, 1.0, RSTICK_RIGHT),
            (Axis::RightStickY, 1.0, RSTICK_UP),
            (Axis::RightStickY, -1.0, RSTICK_DOWN),
        ] {
            if pad.value(axis) * sign > AXIS_BUTTON {
                phys |= 1 << bit;
            }
        }
        // gilrs Y is up-positive, DirectInput lY down-positive.
        let axis = [
            axis_value(pad.value(Axis::LeftStickX)),
            axis_value(-pad.value(Axis::LeftStickY)),
        ];
        (phys, axis)
    }

    // One poll through the pad map: the state the game maps with th08.cfg, and the word bits the map adds.
    pub fn poll(&mut self) -> (PadState, u16) {
        let (phys, axis) = self.read();
        self.map.apply(phys, axis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The logical indices the port exposes match the DirectInput order the game reads from th08.cfg.
    #[test]
    fn button_order() {
        use Button::*;
        assert_eq!(
            BUTTONS,
            [
                South, East, West, North, LeftTrigger, RightTrigger, LeftTrigger2, RightTrigger2,
                Select, Start, LeftThumb, RightThumb, DPadUp, DPadDown, DPadLeft, DPadRight,
            ]
        );
        assert_eq!(MENU_BUTTON, 8);
    }

    // gilrs axis values are −1..1, DirectInput ranges are ±1000.
    #[test]
    fn axis_range() {
        assert_eq!(axis_value(1.0), 1000);
        assert_eq!(axis_value(-1.0), -1000);
        assert_eq!(axis_value(0.0), 0);
        assert_eq!(axis_value(2.0), 1000);
        assert_eq!(axis_value(-2.0), -1000);
        assert_eq!(axis_value(0.5), 500);
    }
}
