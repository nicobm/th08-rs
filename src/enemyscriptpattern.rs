//! Enemy-script opcode callbacks (`EnemyScripts` / `g_EnemyScriptFuncs` in Cirno-Labs/th08).
#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

pub(crate) mod ops_bullet;
pub(crate) mod ops_enemy;
pub(crate) mod ops_flow;
pub(crate) mod ops_laser;
pub(crate) mod ops_move;
pub(crate) mod ops_native;
pub(crate) mod ops_spell;
pub(crate) mod ops_var;
