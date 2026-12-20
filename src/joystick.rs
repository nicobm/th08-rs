//! Pure-Rust Linux joystick backend for `Input_PollJoystick` 0x43D120 (15 §1.1).
//!
//! Reads the standard Linux joystick ABI (`/dev/input/js0..js7`) directly in
//! non-blocking mode using `std::fs` — zero external gamepad library, zero
//! `libudev`, zero C dependencies, zero `unsafe`, and plug-and-play hot-plugging.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use crate::core::input::PadState;
use crate::platform::padmap::{DPAD_DOWN, DPAD_LEFT, DPAD_RIGHT, DPAD_UP};

const O_NONBLOCK: i32 = 0o4000;
const JS_EVENT_BUTTON: u8 = 0x01;
const JS_EVENT_AXIS: u8 = 0x02;
const JS_EVENT_INIT: u8 = 0x80;
const JS_SCAN_INTERVAL: Duration = Duration::from_secs(1);

// Button index of Select / Back / View: opens the port menu.
pub const MENU_BUTTON: usize = 8;

// Linux input event codes (ABI-stable across kernels) used to map joydev button indices
// to canonical physical positions matching `th06-rs`.
const BTN_MISC: u16 = 0x100;
const BTN_JOYSTICK: u16 = 0x120;
const BTN_A: u16 = 0x130; // BTN_SOUTH — Xbox A / PS Cross
const BTN_B: u16 = 0x131; // BTN_EAST — Xbox B / PS Circle
const BTN_X: u16 = 0x133; // BTN_NORTH — Xbox X / PS Square (Linux xpad sends 0x133 for X)
const BTN_Y: u16 = 0x134; // BTN_WEST — Xbox Y / PS Triangle (Linux xpad sends 0x134 for Y)
const BTN_TL: u16 = 0x136; // Xbox LB / PS L1
const BTN_TR: u16 = 0x137; // Xbox RB / PS R1
const BTN_TL2: u16 = 0x138; // Xbox LT / PS L2
const BTN_TR2: u16 = 0x139; // Xbox RT / PS R2
const BTN_SELECT: u16 = 0x13a; // Xbox View / Back
const BTN_START: u16 = 0x13b; // Xbox Menu (≡) / Start
const BTN_THUMBL: u16 = 0x13d;
const BTN_THUMBR: u16 = 0x13e;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;
const KEY_MAX: u16 = 0x2ff;

// Presses kept for `take_presses`.
const MAX_PRESSES: usize = 16;

// Stick deflection (of ±1000) that counts as using the pad.
const IN_USE: i32 = 300;

/// Parses a Linux sysfs hex bitmask (e.g. `/sys/class/input/js0/device/capabilities/key`)
/// into an ascending list of set bit indices.
fn parse_linux_bitmask(text: &str) -> Vec<u16> {
    let word_bits = usize::BITS as usize;
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut set_bits = Vec::new();
    for (word_idx, word) in words.iter().rev().enumerate() {
        let Ok(val) = usize::from_str_radix(word, 16) else {
            continue;
        };
        if val == 0 {
            continue;
        }
        for bit in 0..word_bits {
            if (val & (1usize << bit)) != 0
                && let Ok(code) = u16::try_from(word_idx * word_bits + bit)
            {
                set_bits.push(code);
            }
        }
    }
    set_bits
}

/// Computes the exact `joydev` button-index -> Linux `BTN_*` mapping from the
/// set bits in `capabilities/key`, mirroring `drivers/input/joydev.c`.
fn joydev_button_map_from_key_bits(key_bits: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for &code in key_bits {
        if (BTN_JOYSTICK..=KEY_MAX).contains(&code) {
            out.push(code);
        }
    }
    for &code in key_bits {
        if (BTN_MISC..BTN_JOYSTICK).contains(&code) {
            out.push(code);
        }
    }
    out
}

/// Maps a Linux `BTN_*` code to `padmap`'s canonical physical bit index.
fn canonical_button(code: u16) -> Option<usize> {
    match code {
        BTN_A => Some(0),
        BTN_B => Some(1),
        BTN_X => Some(2),
        BTN_Y => Some(3),
        BTN_TL => Some(4),
        BTN_TR => Some(5),
        BTN_TL2 => Some(6),
        BTN_TR2 => Some(7),
        BTN_SELECT => Some(MENU_BUTTON),
        BTN_START => Some(9),
        BTN_THUMBL => Some(10),
        BTN_THUMBR => Some(11),
        BTN_DPAD_UP => Some(DPAD_UP),
        BTN_DPAD_DOWN => Some(DPAD_DOWN),
        BTN_DPAD_LEFT => Some(DPAD_LEFT),
        BTN_DPAD_RIGHT => Some(DPAD_RIGHT),
        _ => None,
    }
}

struct LinuxJsDevice {
    file: File,
    name: String,
    button_map: Vec<u16>,
    semantic_gamepad: bool,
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
                let button_map = std::fs::read_to_string(format!(
                    "/sys/class/input/js{idx}/device/capabilities/key"
                ))
                .map(|s| joydev_button_map_from_key_bits(&parse_linux_bitmask(&s)))
                .unwrap_or_default();
                let semantic_gamepad = button_map.contains(&BTN_A);
                log::info!("gamepad connected: {name} ({path})");
                return Some(Self {
                    file,
                    name,
                    button_map,
                    semantic_gamepad,
                    buttons: 0,
                    axis: [0, 0],
                    dpad: [0, 0],
                });
            }
        }
        None
    }

    fn map_button(&self, num: usize) -> Option<usize> {
        if self.semantic_gamepad {
            let code = *self.button_map.get(num)?;
            canonical_button(code)
        } else if num < 16 {
            Some(num)
        } else {
            None
        }
    }

    fn queue_press(presses: &mut Vec<usize>, button: usize) {
        if presses.len() < MAX_PRESSES {
            presses.push(button);
        }
    }

    fn edge_pressed(presses: &mut Vec<usize>, from: i32, to: i32, negative: bool, button: usize) {
        let down = |v: i32| if negative { v < -300 } else { v > 300 };
        if !down(from) && down(to) {
            Self::queue_press(presses, button);
        }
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
                    for ev in buf[..n].as_chunks::<8>().0 {
                        let val = i16::from_le_bytes([ev[4], ev[5]]);
                        let kind = ev[6];
                        let num = ev[7] as usize;
                        let is_init = kind & JS_EVENT_INIT != 0;
                        match kind & !JS_EVENT_INIT {
                            JS_EVENT_BUTTON => {
                                if let Some(btn) = self.map_button(num) {
                                    let pressed = val != 0;
                                    if pressed {
                                        self.buttons |= 1 << btn;
                                        if !is_init {
                                            used = true;
                                            if btn == MENU_BUTTON {
                                                menu = true;
                                            }
                                            Self::queue_press(&mut presses, btn);
                                        }
                                    } else {
                                        self.buttons &= !(1 << btn);
                                    }
                                }
                            }
                            JS_EVENT_AXIS => {
                                let scaled = (i32::from(val) * 1000) / 32767;
                                match num {
                                    0 => self.axis[0] = scaled,
                                    1 => self.axis[1] = scaled,
                                    6 => {
                                        let was = self.dpad[0];
                                        self.dpad[0] = scaled;
                                        if !is_init {
                                            Self::edge_pressed(
                                                &mut presses,
                                                was,
                                                scaled,
                                                true,
                                                DPAD_LEFT,
                                            );
                                            Self::edge_pressed(
                                                &mut presses,
                                                was,
                                                scaled,
                                                false,
                                                DPAD_RIGHT,
                                            );
                                        }
                                    }
                                    7 => {
                                        let was = self.dpad[1];
                                        self.dpad[1] = scaled;
                                        if !is_init {
                                            Self::edge_pressed(
                                                &mut presses,
                                                was,
                                                scaled,
                                                true,
                                                DPAD_UP,
                                            );
                                            Self::edge_pressed(
                                                &mut presses,
                                                was,
                                                scaled,
                                                false,
                                                DPAD_DOWN,
                                            );
                                        }
                                    }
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

    pub fn active_name(&self) -> Option<String> {
        self.dev.as_ref().map(|d| d.name.clone())
    }

    pub fn read(&mut self) -> (u32, [i32; 2]) {
        self.pump();
        if let Some(dev) = &self.dev {
            return dev.phys_and_axis();
        }
        (0, [0, 0])
    }

    pub fn poll(&mut self) -> (PadState, u16) {
        let (phys, axis) = self.read();
        self.map.apply(phys, axis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_button_is_select() {
        assert_eq!(MENU_BUTTON, 8);
    }

    #[test]
    fn button_limit() {
        assert_eq!(MAX_PRESSES, 16);
    }

    #[test]
    fn xpad_semantic_mapping() {
        // Typical Linux xpad order: A, B, X, Y, LB, RB, SELECT, START, MODE, THUMBL, THUMBR.
        const BTN_MODE: u16 = 0x13c;
        let map = joydev_button_map_from_key_bits(&[
            BTN_A, BTN_B, BTN_X, BTN_Y, BTN_TL, BTN_TR, BTN_SELECT, BTN_START, BTN_MODE,
            BTN_THUMBL, BTN_THUMBR,
        ]);
        let mapped: Vec<Option<usize>> = map.iter().copied().map(canonical_button).collect();
        assert_eq!(
            mapped,
            vec![
                Some(0),           // A -> South (Shot)
                Some(1),           // B -> East (Bomb)
                Some(2),           // X -> West (Skip)
                Some(3),           // Y -> North
                Some(4),           // LB -> LeftTrigger
                Some(5),           // RB -> RightTrigger (Focus)
                Some(MENU_BUTTON), // Select -> port menu
                Some(9),           // Start -> original Pause
                None,              // Mode (Xbox guide) -> ignored
                Some(10),          // L3
                Some(11),          // R3
            ]
        );
    }
}
