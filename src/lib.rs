//! th08 app: game window, settings, platform services, data sources, input and pacer.

#![forbid(unsafe_code)]

// Cirno-Labs/th08 `src/*.cpp` units, in the same order (see docs/CIRNO_MODULES.md).
pub mod app;
pub mod archive;
pub mod ascii;
pub mod bomb;
pub mod bomb_alice;
pub mod bomb_marisa;
pub mod bomb_remilia;
pub mod bomb_sakuya;
pub mod bomb_youmu;
pub mod bomb_yukari;
pub mod bomb_yuyuko;
pub mod bullet;
pub mod chain;
pub mod dsutil;
pub mod effect;
pub mod ending;
pub mod enemy;
pub mod enemyscript;
pub mod enemyscriptpattern;
pub mod file;
pub mod filemodes;
pub mod gamemanager;
pub mod gui;
pub mod item;
pub mod log;
pub mod lzss;
pub mod mainmenu;
pub mod midi;
pub mod mididevice;
pub mod mmtimer;
pub mod musicscreen;
pub mod player;
pub mod playershot;
pub mod practicebgm;
pub mod replay;
pub mod resultscreen;
pub mod rng;
pub mod scoredat;
pub mod screeneffect;
pub mod sound;
pub mod spellcard;
pub mod spritedraw;
pub mod spriteengine;
pub mod stage;
pub mod textsurface;
pub mod unsorted;
pub mod unsorted18d7f68;
pub mod unsorted43efef;
pub mod unsorted4418c0;
pub mod unsorted445453;
pub mod utils;

// Port layers and support modules.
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
pub mod replay_runner;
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
