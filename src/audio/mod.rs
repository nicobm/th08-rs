//! th08 audio output: pure-Rust `oxisound-pulse` mixer executing the core's `SoundCmd`s and MIDI BGM sequencer / synth.

#[expect(clippy::module_inception, reason = "module matches its directory")]
pub mod audio;
pub mod bgm;
pub mod midi;
