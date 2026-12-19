//! Neutral start-up and game-folder helpers (independent of any settings UI).

use crate::i18n::Lang;
use crate::settings;
use crate::settings::{Origin, Settings};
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

#[derive(Debug, PartialEq)]
enum Choice {
    Configured(PathBuf),
    Bundled(PathBuf),
    // Folder given on the command line / TH08_DIR without th08.dat.
    Invalid(String),
    Ask,
}

// Lookup order: valid CLI / env / port.cfg folder; invalid CLI/env folder is an error; bundled folder (a package's
// own data beats the port.cfg folder shared by every build); valid port.cfg folder; no folder.
fn choose_game_dir(s: &Settings, bundled: impl FnOnce() -> Option<PathBuf>) -> Choice {
    let mut bundled = Some(bundled);
    if s.origin("game_dir") <= Origin::PortCfg
        && let Some(d) = bundled.take().and_then(|f| f())
    {
        return Choice::Bundled(d);
    }
    if let Some(d) = &s.game_dir {
        if is_game_dir(d) {
            return Choice::Configured(d.clone());
        }
        let msg = format!("{}: no th08.dat or th08.pak in this folder", d.display());
        if s.origin("game_dir") > Origin::PortCfg {
            return Choice::Invalid(msg);
        }
        log::warn!("port.cfg {msg}");
    }
    match bundled.and_then(|f| f()) {
        Some(d) => Choice::Bundled(d),
        None => Choice::Ask,
    }
}

// The game folder to run; Err = the folder given on the command line / TH08_DIR is invalid or none was found.
pub fn resolve_game_dir(s: &Settings) -> Result<PathBuf, String> {
    match choose_game_dir(s, bundled_game_dir) {
        Choice::Configured(d) => Ok(d),
        Choice::Bundled(d) => {
            log::info!("bundled game folder: {}", d.display());
            Ok(d)
        }
        Choice::Invalid(msg) => Err(msg),
        Choice::Ask => Err(
            "no game folder configured (pass a folder containing th08.dat or th08.pak, or set TH08_DIR)"
                .to_owned(),
        ),
    }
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
