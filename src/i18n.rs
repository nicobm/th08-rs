//! Port-menu languages: system locale detection and built-in English UI strings.
//! The ja/ru string tables and bundled fonts were removed with `i18n/` in `0fd3ff8`.

use crate::settings::{ENTRIES, Entry, Group};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Ja,
    En,
    Ru,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Ja, Lang::En, Lang::Ru];
    // Languages with a string table; English is the source text.
    pub const TRANSLATED: [Lang; 2] = [Lang::Ja, Lang::Ru];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ja => "ja",
            Lang::En => "en",
            Lang::Ru => "ru",
        }
    }

    pub fn from_code(c: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == c)
    }

    // BCP 47 (`ja-JP`) or POSIX (`ru_RU.UTF-8`) tag: ja / ru, everything else English.
    pub fn from_locale(tag: &str) -> Lang {
        let primary = tag
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match primary.as_str() {
            "ja" => Lang::Ja,
            "ru" => Lang::Ru,
            _ => Lang::En,
        }
    }
}

fn os_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
}

// The `language` setting resolved: None (auto) = the system locale.
pub fn resolve(pref: Option<Lang>) -> Lang {
    pref.unwrap_or_else(|| os_locale().map_or(Lang::En, |t| Lang::from_locale(&t)))
}

// Port-menu, overlay, and runtime status strings: id → English. `{name}` placeholders are filled by `ui_fmt`.
pub const UI: &[(&str, &str)] = &[
    (
        "cheats_nosave",
        "Cheats on: {list}. Scores and replays are not saved.",
    ),
    ("loading", "Loading th08.dat…"),
    ("save_failed", "Could not save {name}: {err}"),
    ("not_set", "(not set)"),
    ("set_by", "set by {source}"),
    ("resume", "Resume"),
    ("paused_title", "Pause"),
    ("volume", "Volume"),
    ("quit_title", "Quit to title…"),
    ("stage_line", "Stage {stage} · {difficulty}"),
    ("settings_heading", "Settings"),
    ("retry_title", "Give up and retry…"),
    ("quit_ask", "Quit to title?"),
    ("retry_ask", "Give up and retry?"),
    ("quit_note", "This run ends here. Its replay is not saved."),
    (
        "retry_note",
        "This run starts again from the beginning. Its replay is not saved.",
    ),
    ("keep_playing", "Keep playing"),
    ("quit_do", "Quit to title"),
    ("retry_do", "Retry"),
    ("help_resume", "Close this menu and return to the stage."),
    ("help_screenshot", "Save a PNG picture of the paused game."),
    (
        "help_settings",
        "Sound, display, accessibility and language options.",
    ),
    (
        "help_speed",
        "Game speed: slow motion for practice, or the replay speed.",
    ),
    ("help_retry", "Give up this run and start it again."),
    ("help_quit", "End this run and go back to the title screen."),
    ("help_keep", "Go back to the pause menu."),
    ("settings_picture", "Picture"),
    ("settings_advanced", "Advanced"),
    ("reset_page", "Reset this page…"),
    ("reset_page_ask", "Reset this page? Press again"),
    (
        "help_reset_page",
        "Set every option on this page back to its default.",
    ),
    ("word_off", "Off"),
    ("word_on", "On"),
    ("device_keyboard", "Keyboard"),
    ("hint_move", "move"),
    ("hint_change", "change"),
    ("hint_select", "select"),
    ("hint_back", "back"),
    ("hint_resume", "resume"),
    ("hint_tabs", "tabs"),
    ("version", "ver {version}"),
    ("input_shot", "SHOT"),
    ("input_bomb", "BOMB"),
    ("input_focus", "FOCUS"),
    ("input_pause", "PAUSE"),
    ("replay_paused", "Paused"),
    ("replay_rate", "{rate}×"),
    ("screenshot", "Screenshot"),
    ("screenshot_saved", "Screenshot saved: {path}"),
    ("screenshot_failed", "Screenshot failed: {err}"),
    ("slow_motion", "Speed"),
    (
        "slow_nosave",
        "Slow motion was used: score.dat and replays are not saved until the game is restarted.",
    ),
    ("now_playing", "Now playing: {title}"),
];

type Table = HashMap<String, String>;

fn source(_lang: Lang) -> Option<&'static str> {
    None
}

// `[entry.scale] label = …` → `entry.scale.label`; nested tables (words) join the same way.
fn flatten(prefix: &str, t: &toml::Table, out: &mut Table) {
    for (k, v) in t {
        let id = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match v {
            toml::Value::Table(sub) => flatten(&id, sub, out),
            toml::Value::String(s) => {
                out.insert(id, s.clone());
            }
            other => panic!("i18n: {id} is {other:?}, expected text"),
        }
    }
}

fn parse(text: &str) -> Table {
    let t: toml::Table = text.parse().expect("i18n table");
    let mut out = Table::new();
    flatten("", &t, &mut out);
    out
}

fn table(lang: Lang) -> Option<&'static Table> {
    static JA: OnceLock<Table> = OnceLock::new();
    static RU: OnceLock<Table> = OnceLock::new();
    let text = source(lang)?;
    let cell = match lang {
        Lang::Ja => &JA,
        Lang::Ru => &RU,
        Lang::En => return None,
    };
    Some(cell.get_or_init(|| parse(text)))
}

// The translation of `id`, or the English text when the table has none.
pub fn tr<'a>(lang: Lang, id: &str, en: &'a str) -> &'a str {
    match table(lang).and_then(|t| t.get(id)) {
        Some(s) => s.as_str(),
        None => en,
    }
}

pub fn ui(lang: Lang, id: &str) -> &'static str {
    let en = UI
        .iter()
        .find(|(k, _)| *k == id)
        .unwrap_or_else(|| panic!("i18n: no UI string {id}"))
        .1;
    tr(lang, &format!("ui.{id}"), en)
}

// `ui` with `{name}` placeholders replaced.
pub fn ui_fmt(lang: Lang, id: &str, args: &[(&str, &str)]) -> String {
    let mut s = ui(lang, id).to_string();
    for (k, v) in args {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

pub fn group_title(lang: Lang, g: Group) -> &'static str {
    tr(lang, &format!("group.{}", g.id()), g.title())
}

pub fn label(lang: Lang, e: &Entry) -> &'static str {
    tr(lang, &format!("entry.{}.label", e.key), e.label)
}

pub fn summary(lang: Lang, e: &Entry) -> &'static str {
    tr(lang, &format!("entry.{}.summary", e.key), e.summary)
}

pub fn help(lang: Lang, e: &Entry) -> &'static str {
    tr(lang, &format!("entry.{}.help", e.key), e.help)
}

// Only units with words (" frames") are translated; symbols ("%", "×") stay.
fn unit_translated(e: &Entry) -> bool {
    e.unit.chars().any(char::is_alphabetic)
}

pub fn unit(lang: Lang, e: &Entry) -> &'static str {
    tr(lang, &format!("entry.{}.unit", e.key), e.unit)
}

// Display word of `value` (`Entry::words`), None when the entry has none for it.
pub fn word(lang: Lang, e: &Entry, value: &str) -> Option<&'static str> {
    let (_, en) = e.words.iter().find(|(v, _)| *v == value)?;
    Some(tr(lang, &format!("entry.{}.words.{value}", e.key), en))
}

// Every id a translated table must hold, with its English text.
pub fn source_strings() -> Vec<(String, &'static str)> {
    let mut v: Vec<(String, &'static str)> =
        UI.iter().map(|(k, en)| (format!("ui.{k}"), *en)).collect();
    v.extend(
        Group::ALL
            .iter()
            .map(|g| (format!("group.{}", g.id()), g.title())),
    );
    for e in ENTRIES {
        let k = e.key;
        v.push((format!("entry.{k}.label"), e.label));
        v.push((format!("entry.{k}.summary"), e.summary));
        v.push((format!("entry.{k}.help"), e.help));
        if unit_translated(e) {
            v.push((format!("entry.{k}.unit"), e.unit));
        }
        for (val, w) in e.words {
            v.push((format!("entry.{k}.words.{val}"), *w));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tags() {
        assert_eq!(Lang::from_locale("ja-JP"), Lang::Ja);
        assert_eq!(Lang::from_locale("ja"), Lang::Ja);
        assert_eq!(Lang::from_locale("ru_RU.UTF-8"), Lang::Ru);
        assert_eq!(Lang::from_locale("RU"), Lang::Ru);
        assert_eq!(Lang::from_locale("en-US"), Lang::En);
        assert_eq!(Lang::from_locale("de_DE@euro"), Lang::En);
        assert_eq!(Lang::from_locale("C"), Lang::En);
        assert_eq!(Lang::from_locale(""), Lang::En);
        assert_eq!(resolve(Some(Lang::Ru)), Lang::Ru);
    }

    #[test]
    fn lookups() {
        let e = crate::settings::find("rank").unwrap();
        assert_eq!(label(Lang::En, e), "Difficulty");
        assert_eq!(word(Lang::En, e, "hard"), Some("Hard"));
        assert_eq!(word(Lang::Ru, e, "zz"), None);
        assert_eq!(
            ui_fmt(Lang::En, "set_by", &[("source", "--stage")]),
            "set by --stage"
        );
        assert_eq!(group_title(Lang::En, Group::Display), "Display");
    }
}
