//! Pure-Rust Linux joystick backend for `Input_PollJoystick` 0x43D120 (15 §1.1).
//!
//! Reads the standard Linux joystick ABI (`/dev/input/js0..js7`) directly in
//! non-blocking mode using `std::fs` — zero `gilrs`, zero `libudev`, zero C
//! dependencies, zero `unsafe`, and plug-and-play hot-plugging.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};
use th08_core::input::PadState;

const O_NONBLOCK: i32 = 0o4000;
const JS_EVENT_BUTTON: u8 = 0x01;
const JS_EVENT_AXIS: u8 = 0x02;
const JS_EVENT_INIT: u8 = 0x80;
const JS_SCAN_INTERVAL: Duration = Duration::from_secs(1);

// Button index of Select / Back / View: opens the port menu.
pub const MENU_BUTTON: usize = 8;

// Compatibility stub kept for callers expecting `android_button`.
pub const ANDROID_KEYS: [u32; 16] = [0; 16];

// Presses kept for `take_presses`.
const MAX_PRESSES: usize = 16;

// Stick deflection (of ±1000) that counts as using the pad (hides the touch overlay).
const IN_USE: i32 = 300;

// Hat axis value (−1..1) that counts as a d-pad press.
const HAT_DEAD: f32 = 0.5;

// Deflection (−1..1) past which an axis bound as a button is down.
#[cfg(any(not(target_os = "linux"), feature = "gamepad-linux"))]
const AXIS_BUTTON: f32 = 0.5;

// Gamepad button index of an Android keycode.
pub fn android_button(code: u32) -> Option<usize> {
    ANDROID_KEYS.iter().position(|&k| k == code)
}

// DIPROP_RANGE ±1000 on every axis (EnumObjects callback 0x445E3D); `v` is a −1..1 deflection.
fn axis_value(v: f32) -> i32 {
    (v.clamp(-1.0, 1.0) * 1000.0) as i32
}

// A gamepad fed by window events (Android key and joystick motion events).
#[derive(Clone, Debug, Default)]
pub struct EventPad {
    // Buttons, and lX/lY: the stick, with a pressed hat direction at full deflection over it.
    pub state: PadState,
    stick: [i32; 2],
    // Hat direction per axis: −1, 0 or 1.
    hat: [i32; 2],
    // Connected gamepad names (Android: InputDevice enumeration).
    pub devices: Vec<String>,
    // Any button or stick input seen since the last release.
    seen: bool,
}

impl EventPad {
    pub fn button(&mut self, i: usize, down: bool) {
        if down {
            self.state.buttons |= 1 << i;
        } else {
            self.state.buttons &= !(1 << i);
        }
        self.seen = true;
    }

    // Stick deflection, −1..1 per axis, y down-positive (Android AXIS_Y, like DirectInput lY).
    pub fn stick(&mut self, x: f32, y: f32) {
        self.stick = [axis_value(x), axis_value(y)];
        self.seen |= self.stick.iter().any(|v| v.abs() > IN_USE);
        self.mix();
    }

    // D-pad sent as AXIS_HAT_X / AXIS_HAT_Y, −1..1 per axis, y down-positive; centred releases it.
    pub fn hat(&mut self, x: f32, y: f32) {
        let dir = |v: f32| {
            if v > HAT_DEAD {
                1
            } else if v < -HAT_DEAD {
                -1
            } else {
                0
            }
        };
        self.hat = [dir(x), dir(y)];
        self.seen |= self.hat != [0, 0];
        self.mix();
    }

    fn mix(&mut self) {
        for i in 0..2 {
            self.state.axis[i] = if self.hat[i] == 0 {
                self.stick[i]
            } else {
                self.hat[i] * 1000
            };
        }
    }

    // A device went away: everything held is released.
    pub fn release(&mut self) {
        self.state = PadState::default();
        self.stick = [0, 0];
        self.hat = [0, 0];
    }
}

// Splits winit touch events on Android: joystick motion arrives as `Touch` moves of a device with no pointer down (a
// screen always sends a press first; a stick never does), with the raw AXIS_X / AXIS_Y as the location.
#[derive(Clone, Debug)]
pub struct StickFilter<D> {
    down: std::collections::HashMap<D, u32>,
}

impl<D> Default for StickFilter<D> {
    fn default() -> Self {
        Self {
            down: std::collections::HashMap::new(),
        }
    }
}

impl<D: Eq + std::hash::Hash + Copy> StickFilter<D> {
    // Some((x, y)) when the event is stick motion, None for a touch.
    pub fn classify(
        &mut self,
        dev: D,
        phase: winit::event::TouchPhase,
        x: f32,
        y: f32,
    ) -> Option<(f32, f32)> {
        use winit::event::TouchPhase::*;
        let n = self.down.entry(dev).or_insert(0);
        match phase {
            Started => *n += 1,
            Ended | Cancelled => *n = n.saturating_sub(1),
            Moved if *n == 0 => return Some((x, y)),
            Moved => {}
        }
        None
    }
}

struct LinuxJsDevice {
    file: File,
    name: String,
    buttons: u32,
    axis: [i32; 2],
    dpad: [i32; 2],
}

impl LinuxJsDevice {
    fn try_open() -> Option<Self> {
        for idx in 0..8 {
            let path = format!("/dev/input/js{idx}");
            if let Ok(file) = OpenOptions::new()
                .read(true)
                .custom_flags(O_NONBLOCK)
                .open(&path)
            {
                let name = std::fs::read_to_string(format!("/sys/class/input/js{idx}/device/name"))
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_else(|_| format!("Gamepad {idx}"));
                log::info!("gamepad connected: {name} ({path})");
                return Some(Self {
                    file,
                    name,
                    buttons: 0,
                    axis: [0, 0],
                    dpad: [0, 0],
                });
            }
        }
        None
    }

    /// Reads all queued 8-byte Linux `js_event` packets.
    /// Returns `(disconnected, used, menu_pressed, button_presses)`.
    fn drain(&mut self) -> (bool, bool, bool, Vec<usize>) {
        let mut buf = [0u8; 8 * 16];
        let mut used = false;
        let mut menu = false;
        let mut presses = Vec::new();
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => return (true, used, menu, presses),
                Ok(n) => {
                    for ev in buf[..n].chunks_exact(8) {
                        let val = i16::from_le_bytes([ev[4], ev[5]]);
                        let kind = ev[6];
                        let num = ev[7] as usize;
                        let is_init = kind & JS_EVENT_INIT != 0;
                        match kind & !JS_EVENT_INIT {
                            JS_EVENT_BUTTON if num < 16 => {
                                let pressed = val != 0;
                                if pressed {
                                    self.buttons |= 1 << num;
                                    if !is_init {
                                        used = true;
                                        if num == MENU_BUTTON {
                                            menu = true;
                                        }
                                        if presses.len() < MAX_PRESSES {
                                            presses.push(num);
                                        }
                                    }
                                } else {
                                    self.buttons &= !(1 << num);
                                }
                            }
                            JS_EVENT_AXIS => {
                                let scaled = (i32::from(val) * 1000) / 32767;
                                match num {
                                    0 => self.axis[0] = scaled,
                                    1 => self.axis[1] = scaled,
                                    6 => self.dpad[0] = scaled,
                                    7 => self.dpad[1] = scaled,
                                    _ => {}
                                }
                                if !is_init && scaled.abs() > IN_USE {
                                    used = true;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    return (false, used, menu, presses);
                }
                Err(_) => return (true, used, menu, presses),
            }
        }
    }

    fn phys_and_axis(&self) -> (u32, [i32; 2]) {
        use crate::platform::padmap::*;
        let mut phys = self.buttons;
        if self.dpad[0] < -300 {
            phys |= 1 << DPAD_LEFT;
        } else if self.dpad[0] > 300 {
            phys |= 1 << DPAD_RIGHT;
        }
        if self.dpad[1] < -300 {
            phys |= 1 << DPAD_UP;
        } else if self.dpad[1] > 300 {
            phys |= 1 << DPAD_DOWN;
        }
        (phys, self.axis)
    }
}

#[derive(Default)]
pub struct Joystick {
    dev: Option<LinuxJsDevice>,
    next_scan: Option<Instant>,
    pub events: EventPad,
    pub map: crate::platform::padmap::PadMap,
    menu: bool,
    presses: Vec<usize>,
    used: bool,
}

impl Joystick {
    pub fn new() -> Self {
        Self {
            dev: LinuxJsDevice::try_open(),
            next_scan: Some(Instant::now() + JS_SCAN_INTERVAL),
            ..Default::default()
        }
    }

    // Polls `/dev/input/js*` events and handles plug-and-play hot-plugging.
    pub fn pump(&mut self) {
        if let Some(dev) = &mut self.dev {
            let (disconnected, used, menu, mut presses) = dev.drain();
            if used {
                self.used = true;
            }
            if menu {
                self.menu = true;
            }
            for p in presses.drain(..) {
                if self.presses.len() < MAX_PRESSES {
                    self.presses.push(p);
                }
            }
            if disconnected {
                log::info!("gamepad disconnected: {}", dev.name);
                self.dev = None;
                self.next_scan = Some(Instant::now() + JS_SCAN_INTERVAL);
            }
        } else {
            let now = Instant::now();
            if self.next_scan.is_none_or(|t| now >= t) {
                self.dev = LinuxJsDevice::try_open();
                self.next_scan = Some(now + JS_SCAN_INTERVAL);
            }
        }
        if std::mem::take(&mut self.events.seen) {
            self.used = true;
        }
    }

    pub fn take_menu(&mut self) -> bool {
        std::mem::take(&mut self.menu)
    }

    pub fn take_presses(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.presses)
    }

    pub fn take_used(&mut self) -> bool {
        self.pump();
        std::mem::take(&mut self.used)
    }

    pub fn needs_pump(&self) -> bool {
        self.dev.is_some()
    }

    pub fn active_name(&self) -> Option<String> {
        self.dev
            .as_ref()
            .map(|d| d.name.clone())
            .or_else(|| self.events.devices.first().cloned())
    }

    pub fn read(&mut self) -> (u32, [i32; 2]) {
        self.pump();
        if let Some(dev) = &self.dev {
            return dev.phys_and_axis();
        }
        (self.events.state.buttons, self.events.state.axis)
    }

    pub fn poll(&mut self) -> (PadState, u16) {
        let (phys, axis) = self.read();
        self.map.apply(phys, axis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::TouchPhase::*;

    #[test]
    fn event_pad_buttons_and_stick() {
        let mut p = EventPad::default();
        p.button(0, true);
        p.button(4, true);
        p.button(0, false);
        p.stick(1.5, -0.7);
        assert_eq!((p.state.buttons, p.state.axis), (1 << 4, [1000, -700]));
        p.release();
        assert_eq!((p.state.buttons, p.state.axis), (0, [0, 0]));
    }

    // The default thresholds (600) see a full deflection as Right / Up.
    #[test]
    fn stick_through_config() {
        let cfg = th08_core::config::Config::default();
        let mut p = EventPad::default();
        p.stick(1.0, -1.0);
        p.button(0, true);
        let mut c = 0;
        let bits = th08_core::input::joystick_bits(&cfg, &p.state, &mut c);
        assert_eq!(
            bits & (th08_core::input::RIGHT | th08_core::input::UP | th08_core::input::SHOT),
            th08_core::input::RIGHT | th08_core::input::UP | th08_core::input::SHOT
        );
    }

    // Moves with nothing pressed on that device are stick motion; presses and the moves between them are touches
    // (adb injects both under one device id).
    #[test]
    fn stick_filter() {
        let mut f = StickFilter::default();
        assert_eq!(f.classify(1u32, Started, 100.0, 50.0), None);
        assert_eq!(f.classify(1, Moved, 110.0, 50.0), None);
        assert_eq!(f.classify(1, Ended, 110.0, 50.0), None);
        assert_eq!(f.classify(2, Moved, 0.5, -1.0), Some((0.5, -1.0)));
        assert_eq!(f.classify(2, Moved, 0.0, 0.0), Some((0.0, 0.0)));
        assert_eq!(f.classify(2, Started, 300.0, 200.0), None);
        assert_eq!(f.classify(2, Moved, 310.0, 200.0), None);
        assert_eq!(f.classify(2, Ended, 310.0, 200.0), None);
        assert_eq!(f.classify(2, Moved, -1.0, 0.0), Some((-1.0, 0.0)));
    }

    fn dirs(p: &EventPad) -> u16 {
        use th08_core::input::{DOWN, LEFT, RIGHT, UP};
        let cfg = th08_core::config::Config::default();
        th08_core::input::joystick_bits(&cfg, &p.state, &mut 0) & (UP | DOWN | LEFT | RIGHT)
    }

    // Hat values past the dead zone are full d-pad presses, y down-positive; inside it nothing is pressed.
    #[test]
    fn hat_bits() {
        use th08_core::input::{DOWN, LEFT, RIGHT, UP};
        let mut p = EventPad::default();
        for (x, y, bits) in [
            (0.0, -1.0, UP),
            (0.0, 1.0, DOWN),
            (-1.0, 0.0, LEFT),
            (1.0, 0.0, RIGHT),
            (1.0, -1.0, RIGHT | UP),
            (-1.0, 1.0, LEFT | DOWN),
            (0.4, -0.4, 0),
            (0.0, 0.0, 0),
        ] {
            p.hat(x, y);
            assert_eq!(dirs(&p), bits, "hat ({x}, {y})");
        }
    }

    // A centred hat releases its direction; the stick shows again, a device going away clears the hat.
    #[test]
    fn hat_release() {
        use th08_core::input::{LEFT, UP};
        let mut p = EventPad::default();
        p.hat(0.0, -1.0);
        assert_eq!(dirs(&p), UP);
        p.hat(0.0, 0.0);
        assert_eq!((dirs(&p), p.state.axis), (0, [0, 0]));
        p.stick(-1.0, 0.1);
        p.hat(0.0, -1.0);
        assert_eq!(dirs(&p), LEFT | UP);
        p.hat(0.0, 0.0);
        assert_eq!((dirs(&p), p.state.axis), (LEFT, [-1000, 100]));
        p.release();
        p.stick(0.0, 0.0);
        assert_eq!((dirs(&p), p.state.axis), (0, [0, 0]));
    }

    // Hat, stick and buttons (d-pad keys arrive as arrow keys) together: the hat wins on its axis, buttons stay.
    #[test]
    fn hat_with_stick_and_buttons() {
        use th08_core::input::{DOWN, RIGHT, SHOT};
        let mut p = EventPad::default();
        p.button(0, true);
        p.stick(1.0, -1.0);
        p.hat(0.0, 1.0);
        assert_eq!(p.state.axis, [1000, 1000]);
        assert_eq!(dirs(&p), RIGHT | DOWN);
        let cfg = th08_core::config::Config::default();
        assert_ne!(
            th08_core::input::joystick_bits(&cfg, &p.state, &mut 0) & SHOT,
            0
        );
        p.stick(0.2, 0.0);
        assert_eq!(dirs(&p), DOWN);
        let mut j = Joystick::default();
        j.events.hat(1.0, 0.0);
        assert!(j.take_used());
        assert_eq!(j.poll().0.axis, [1000, 0]);
    }

    // The event pad's input marks the pad as used once.
    #[test]
    fn used_flag() {
        let mut j = Joystick::default();
        assert!(!j.take_used());
        j.events.button(1, true);
        assert!(j.take_used());
        assert!(!j.take_used());
    }
}
