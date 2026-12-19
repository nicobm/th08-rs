//! Wayland app_id setup matching the desktop entry (`assets/th08-rs.svg`).

use winit::window::{Window, WindowAttributes};

#[cfg(target_os = "linux")]
const APP_ID: &str = "th08";

pub fn sizes() -> Vec<(u32, Vec<u8>)> {
    Vec::new()
}

pub fn attrs(attrs: WindowAttributes) -> WindowAttributes {
    #[cfg(target_os = "linux")]
    let attrs =
        winit::platform::wayland::WindowAttributesExtWayland::with_name(attrs, APP_ID, APP_ID);
    attrs
}

pub fn created(_window: &Window) {}
