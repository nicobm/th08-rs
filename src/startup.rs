//! Neutral start-up and game-folder helpers (independent of any settings UI).

use crate::i18n::Lang;
use crate::settings;
use crate::settings::{Origin, Settings};
use std::fs;
use std::path::{Path, PathBuf};

pub fn version_line() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

pub fn short_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

// A game folder holds th08.dat or its repacked th08.pak (any letter case).
pub fn is_game_dir(dir: &Path) -> bool {
    crate::core::content::CONTENT_FILES
        .iter()
        .any(|n| crate::sources::find_file(dir, n).is_file())
}

// Platform dirs, looked up by the entry point and passed to the settings: config = `directories`
// BaseDirs config dir + th08 ($XDG_CONFIG_HOME/th08 = ~/.config/th08); saves there, else next to
// the binary.
pub fn desktop_dirs() -> settings::PlatformDirs {
    let base = directories::BaseDirs::new();
    let config = base.as_ref().map(|d| d.config_dir().join("th08"));
    let save = config.clone().or_else(exe_dir);
    let mut soundfonts: Vec<PathBuf> = [
        "/usr/share/soundfonts",
        "/usr/share/sounds/sf2",
        "/usr/share/sf2",
        "/usr/local/share/soundfonts",
        "/usr/local/share/sounds/sf2",
    ]
    .iter()
    .map(Into::into)
    .collect();
    if let Some(d) = &base {
        soundfonts.push(d.data_dir().join("soundfonts"));
    }
    settings::PlatformDirs {
        config,
        save,
        soundfonts,
    }
}

// Directory of the running binary (save fallback when there is no config dir; bundled game files).
fn exe_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

// Bundled game files of a local package: `<exe dir>/game`.
pub fn bundled_candidates(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    exe_dir.map(|d| d.join("game")).into_iter().collect()
}

fn bundled_game_dir() -> Option<PathBuf> {
    bundled_candidates(exe_dir().as_deref())
        .into_iter()
        .find(|d| is_game_dir(d))
}

fn canonical_game_dir(path: &Path, label: &str) -> Result<PathBuf, String> {
    if !is_game_dir(path) {
        return Err(format!(
            "{label} {}: no th08.dat or th08.pak in this folder",
            path.display()
        ));
    }
    fs::canonicalize(path)
        .map_err(|e| format!("cannot resolve {label} {}: {e}", path.display()))
}

/// Resolve the folder to run directly, without any chooser.  The order is:
/// explicit `--assets`, `TH08_ASSETS_DIR`, an explicitly configured
/// `TH08_DIR`/CLI folder, installed `$XDG_DATA_HOME/th08-rs`, a bundled folder,
/// `port.cfg`, and finally the current directory.  Explicit configuration keeps
/// its established precedence over the installed default.  The returned path is
/// canonical.
pub fn resolve_game_dir(s: &Settings, explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return canonical_game_dir(dir, "assets directory");
    }
    if let Some(dir) = std::env::var_os("TH08_ASSETS_DIR").filter(|v| !v.is_empty()) {
        return canonical_game_dir(Path::new(&dir), "TH08_ASSETS_DIR");
    }
    // An explicit setting (CLI or environment) beats a bundled folder.  A port.cfg entry, on
    // the other hand, has always been overridden by a package's own bundled folder.  It also
    // beats a previously installed copy in the XDG data directory.
    if let Some(dir) = &s.game_dir
        && s.origin("game_dir") > Origin::PortCfg
    {
        return canonical_game_dir(dir, "configured game directory");
    }
    if let Some(dir) = crate::installer::installed_data_dir() {
        return canonical_game_dir(&dir, "installed assets directory");
    }
    if let Some(dir) = bundled_game_dir() {
        log::info!("bundled game folder: {}", dir.display());
        return canonical_game_dir(&dir, "bundled game directory");
    }
    if let Some(dir) = &s.game_dir {
        if is_game_dir(dir) {
            return canonical_game_dir(dir, "configured game directory");
        }
        log::warn!(
            "{}: no th08.dat or th08.pak in this folder",
            dir.display()
        );
    }
    if let Ok(cwd) = std::env::current_dir()
        && is_game_dir(&cwd)
    {
        return canonical_game_dir(&cwd, "current directory");
    }
    Err(
        "no game assets found (need th08.dat or th08.pak; thbgm.dat/thbgm.pak is optional)"
            .to_owned(),
    )
}

// "Cheats on: …; no saves" for the active Cheats rows (keys), None when there are none.
pub fn cheats_note(lang: Lang, keys: &[&str]) -> Option<String> {
    if keys.is_empty() {
        return None;
    }
    let names: Vec<&str> = keys
        .iter()
        .filter_map(|k| settings::find(k))
        .map(|e| crate::i18n::label(lang, e))
        .collect();
    Some(crate::i18n::ui_fmt(
        lang,
        "cheats_nosave",
        &[("list", &names.join(", "))],
    ))
}

// What a menu pass asks the app to do.
pub enum Action {
    // Port menu: back to the paused game.
    Resume,
    // Port menu: a PNG screenshot of the paused game's frame.
    Screenshot,
    // Port menu: practice slow motion / replay transport rate (logic frames, frame periods).
    Speed((u32, u32)),
    // Port menu: back to the game, which then quits to the title through its own pause menu.
    QuitToTitle,
    // Port menu: back to the game, which then restarts the run through its own pause menu (R).
    Retry,
}
