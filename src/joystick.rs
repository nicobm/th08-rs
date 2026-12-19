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

// Presses kept for `take_presses`.
const MAX_PRESSES: usize = 16;

// Stick deflection (of ±1000) that counts as using the pad.
const IN_USE: i32 = 300;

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
                            JS_EVENT_BUTTON if num < 16 => {
                                let pressed = val != 0;
                                if pressed {
                                    self.buttons |= 1 << num;
                                    if !is_init {
                                        used = true;
                                        if num == MENU_BUTTON {
                                            menu = true;
                                        }
                                        Self::queue_press(&mut presses, num);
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

    pub fn needs_pump(&self) -> bool {
        self.dev.is_some()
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
}
