//! Build/version identity printed by `th08 --version`.

/// Cargo package version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short git commit embedded at build time, with `-dirty` when tracked files
/// were modified, or `unknown` when built outside a git checkout.
pub const GIT_COMMIT: &str = env!("TH08_GIT_COMMIT");

/// Single-line terminal version label.
pub fn label() -> String {
    format!("th08 {VERSION} (commit {GIT_COMMIT})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_label_contains_package_and_build_identity() {
        let text = label();
        assert_eq!(text, format!("th08 {VERSION} (commit {GIT_COMMIT})"));
        assert!(text.starts_with("th08 "));
        assert!(text.contains(" (commit "));
        assert!(text.ends_with(')'));
    }

    // `VERSION` at the repository root tracks the release version and must stay in sync with Cargo.toml.
    #[test]
    fn version_file_matches_package_version() {
        assert_eq!(include_str!("../VERSION").trim(), VERSION);
    }
}
