//! Android gamepad JNI stub (no-op on Linux).

pub fn take_hat() -> Option<(f32, f32)> {
    None
}
