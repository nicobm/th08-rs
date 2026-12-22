//! th08 app: game window, settings, platform services, data sources, input and pacer.

#![forbid(unsafe_code)]

pub mod app;
pub mod audio;
pub mod core;
pub mod crashlog;
pub mod formats;
pub mod icon;
pub mod installer;
pub mod joystick;
pub mod out;
pub mod pacer;
pub mod platform;
pub mod render;
pub mod replay;
#[cfg(test)]
#[path = "../tools/testkit.rs"]
pub mod testkit;
#[path = "../tools/lib/mod.rs"]
pub mod tools;
pub mod settings;
pub mod single_instance;
pub mod sources;
pub mod startup;
pub mod version;
