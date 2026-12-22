//! th08 game logic core: platform-free `World` state, the `Ctx` frame driver and every ported subsystem.
// Logic transcendentals go through `fmath` (05 §10); the `#![deny(...)]` below bans the std methods
// and interior-mutability types, so an emit holding `&World` cannot change logic state.
#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]
#![forbid(unsafe_code)]

pub use crate::spritedraw as anmmgr;
pub use crate::spriteengine as anmvm;
pub use crate::ascii;
pub mod assets;
pub use crate::bomb;
pub use crate::bullet;
pub use crate::chain;
pub mod config;
pub mod content;
pub mod coreconfig;
pub mod d3dx;
pub use crate::enemyscript as eclvm;
pub use crate::effect;
pub(crate) mod emit;
pub use crate::ending;
pub use crate::enemy;
pub mod fmath;
pub use crate::app as game;
pub use crate::gamemanager as gamemgr;
pub use crate::spellcard as gui;
pub mod host;
pub use crate::gui as hud;
pub use crate::unsorted as input;
pub use crate::item;
pub use crate::mainmenu as menu;
pub use crate::mainmenu::menulist;
pub use crate::gui::msg;
pub use crate::musicscreen as musicroom;
pub use crate::player;
pub use crate::playershot as pshot;
pub use crate::replay;
pub use crate::resultscreen as result;
// Migrated to the Cirno-Labs `src/rng.cpp` unit in `src/rng.rs`; keep the legacy path as a re-export.
pub use crate::rng;
pub use crate::scoredat;
pub use crate::sound;
pub use crate::stage;
pub use crate::unsorted445453 as supervisor;
pub use crate::chain::task;
pub mod testdata;
pub mod trace;
pub mod types;
pub mod utils;
pub mod world;

pub use crate::out::{builtin, drawfmt, drawlist};
pub use crate::textsurface as text;
#[cfg(test)]
pub(crate) mod worldclone;
