//! th08 game logic core: platform-free `World` state, the `Ctx` frame driver and every ported subsystem.
// Logic transcendentals go through `fmath` (05 §10); the `#![deny(...)]` below bans the std methods
// and interior-mutability types, so an emit holding `&World` cannot change logic state.
#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]
#![forbid(unsafe_code)]

pub mod assets;
pub mod config;
pub mod content;
pub mod coreconfig;
pub mod d3dx;
pub(crate) mod emit;
pub mod fmath;
pub mod host;
pub mod testdata;
pub mod trace;
pub mod types;
pub mod utils;
pub mod world;

#[cfg(test)]
pub(crate) mod worldclone;
