//! Android back-callback stub (no-op on Linux).

pub fn callback_active() -> bool {
    false
}

pub fn take() -> u32 {
    0
}
