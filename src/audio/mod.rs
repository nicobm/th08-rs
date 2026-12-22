//! th08 audio output: pure-Rust `oxisound-pulse` mixer executing the core's `SoundCmd`s and MIDI BGM sequencer / synth.

pub use crate::dsutil as audio;
pub mod bgm;
pub use crate::midi;
