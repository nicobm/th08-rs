//! C++ `utils::DebugPrint` / `GuiDebugPrint`: debug-only printf helpers.
//!
//! The original compiles their bodies out unless `DEBUG` is defined. The port
//! routes them to the Rust `log` facade at debug level instead.

/// Equivalent of C++ `utils::DebugPrint`.
pub fn debug_print(args: std::fmt::Arguments<'_>) {
    log::debug!("{args}");
}

/// Equivalent of C++ `utils::GuiDebugPrint`.
pub fn gui_debug_print(args: std::fmt::Arguments<'_>) {
    log::debug!("{args}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_print_helpers_accept_format_arguments() {
        debug_print(format_args!("debug {}", 1));
        gui_debug_print(format_args!("gui debug {}", "ok"));
    }
}
