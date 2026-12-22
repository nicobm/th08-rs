//! Build/version identity printed by `th08 --version`.

/// Cargo package version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short git commit embedded at build time, with `-dirty` when tracked files
/// were modified, or `unknown` when built outside a git checkout.
pub const GIT_COMMIT: &str = env!("TH08_GIT_COMMIT");

/// Single-line terminal version label.
#[must_use]
pub fn label() -> String {
    format!("th08 v{VERSION} (commit {GIT_COMMIT})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_label_contains_package_and_build_identity() {
        let text = label();
        assert_eq!(text, format!("th08 v{VERSION} (commit {GIT_COMMIT})"));
        assert!(text.starts_with("th08 v"));
        assert!(text.contains(" (commit "));
        assert!(text.ends_with(')'));
    }
}
