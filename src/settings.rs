//! Port settings: one typed struct from command-line flags > env vars > `port.cfg` > defaults.

use std::path::PathBuf;
use std::sync::OnceLock;

pub use crate::core::coreconfig::Ending;

// Where a value came from, highest priority last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    #[default]
    Default,
    PortCfg,
    Env,
    Cli,
}

// Who an entry is for: players, or developer/test tooling only (cheats, tools).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Player,
    Dev,
}

// Value type of an entry (drives parsing checks, `--help` and a settings UI).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    // Known choices; the parser may accept aliases too (numbers, short names).
    Enum(&'static [&'static str]),
    // Free text in the given format.
    Text(&'static str),
    // A folder / a file.
    Path,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    GameData,
    Display,
    Keyboard,
    Gamepad,
    StartGame,
    Cheats,
    Tools,
}

impl Group {
    // Title shown in `--help`.
    pub fn title(self) -> &'static str {
        match self {
            Group::GameData => "Game data",
            Group::Display => "Display",
            Group::Keyboard => "Keyboard",
            Group::Gamepad => "Gamepad",
            Group::StartGame => "Start game",
            Group::Cheats => "Cheats/debug",
            Group::Tools => "Recording/tools",
        }
    }
}

const U32: i64 = u32::MAX as i64;
const I32: i64 = i32::MAX as i64;
const I32_MIN: i64 = i32::MIN as i64;
const I64: i64 = i64::MAX;
const I64_MIN: i64 = i64::MIN;

type Setter = fn(&mut Settings, &str) -> Result<(), String>;

// One setting: `key` is the port.cfg key and the `--key` flag (`-` or `_`); `env` the env var. `help` is the
// `--help` text; developer rows are never read from port.cfg.
pub struct Entry {
    pub key: &'static str,
    pub env: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub group: Group,
    pub audience: Audience,
    pub help: &'static str,
    set: Setter,
}

impl Entry {
    pub fn url(&self) -> String {
        self.env
            .strip_prefix("TH08_")
            .unwrap_or(self.env)
            .to_ascii_lowercase()
    }

    pub fn is_bool(&self) -> bool {
        self.kind == Kind::Bool
    }

    // Value hint for `--help`.
    pub fn hint(&self) -> String {
        match self.kind {
            Kind::Bool => String::new(),
            Kind::Int { min, max } if max.checked_sub(min).is_some_and(|d| d <= 1000) => {
                format!("{min}-{max}")
            }
            Kind::Int { .. } => "N".into(),
            Kind::Enum(c) if c.len() <= 9 => c.join("|"),
            Kind::Enum(_) => "NAME".into(),
            Kind::Text(f) => f.into(),
            Kind::Path => "PATH".into(),
            Kind::File => "FILE".into(),
        }
    }

    // Whether `v` is a valid value (parsed into a scratch `Settings`).
    pub fn check(&self, v: &str) -> Result<(), String> {
        self.parse_into(&mut Settings::empty(), v.trim())
    }

    // Type check from `kind`, then the entry's own parser.
    fn parse_into(&self, s: &mut Settings, v: &str) -> Result<(), String> {
        match self.kind {
            Kind::Bool => {
                parse_bool(v)?;
            }
            Kind::Int { min, max } => {
                let n: f64 = v.trim().parse().map_err(|_| "expected a number")?;
                if n < min as f64 || n > max as f64 {
                    return Err(format!("expected {min}-{max}"));
                }
            }
            _ => {}
        }
        (self.set)(s, v)
    }
}

// Platform directories given by the entry point; settings.rs never looks them up itself.
// Desktop: `startup::desktop_dirs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformDirs {
    // Holds port.cfg.
    pub config: Option<PathBuf>,
    // score.dat, th08.cfg, replay/ unless the `save_dir` setting overrides it; None = no saves.
    pub save: Option<PathBuf>,
    // SoundFont search dirs after the `soundfont` setting, in lookup order.
    pub soundfonts: Vec<PathBuf>,
}

impl PlatformDirs {
    pub fn port_cfg(&self) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join("port.cfg"))
    }

    // Tool and test runs: no config dir (no port.cfg) and no save dir unless `save_dir` is set.
    #[must_use]
    pub fn tool(self) -> Self {
        Self {
            config: None,
            save: None,
            soundfonts: self.soundfonts,
        }
    }
}

#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per independent settings-table entry"
)]
pub struct Settings {
    // Effective value text and origin of every entry set from a source (defaults included).
    values: std::collections::BTreeMap<&'static str, (String, Origin)>,
    pub dirs: PlatformDirs,
    // Tool or test run: defaults plus explicit env / CLI only, saves only in an explicit `save_dir`.
    pub hermetic: bool,
    pub game_dir: Option<PathBuf>,
    pub vsync: bool,
    pub keys: crate::platform::keymap::KeyMap,
    pub pads: crate::platform::padmap::PadMap,
    pub save_dir: Option<PathBuf>,
    pub font: Option<String>,
    pub soundfont: Option<PathBuf>,
    pub seed: Option<u16>,
    pub stage: Option<usize>,
    pub stage_frame: u32,
    pub player: Option<u8>,
    pub rank: Option<i32>,
    pub power: Option<f32>,
    pub continues: u8,
    pub ending: Option<Ending>,
    pub replay: Option<String>,
    pub replay_speed: u8,
    pub replay_save: Option<u32>,
    pub input: Option<String>,
    pub invuln: bool,
    pub unlock: bool,
    pub enemy_dmg: i32,
    pub bomb: Option<usize>,
    pub clrd: Option<Vec<u16>>,
    // `<frame>:<type>,<p0>,<p1>,<p2>,<p3>`.
    pub screen_fx: Option<[i64; 6]>,
    pub shot: Option<u64>,
    pub shot_size: Option<(u32, u32)>,
    pub turbo: u32,
    pub present_hz: Option<u32>,
    pub slot_test: Option<usize>,
    pub anm: Option<String>,
    pub anm_int: Vec<(u64, u16)>,
    pub anm_pos: Vec<f32>,
    pub anm_mode: Option<i32>,
    pub se_log: bool,
    pub drawlog: Option<String>,
    pub result_shots: Vec<u32>,
    pub session_rng: Option<i64>,
    pub session_dump: Option<(i64, i64)>,
    pub session_pb: bool,
    pub bdump: bool,
    pub idump: bool,
    pub edump: Option<u8>,
}

impl Default for Settings {
    // The table defaults.
    fn default() -> Self {
        let mut s = Self::empty();
        for e in ENTRIES.iter().filter(|e| !e.default.is_empty()) {
            s.apply(Origin::Default, e.key, e, e.default);
        }
        s
    }
}

impl Settings {
    // Every field at its table default (`empty_holds_table_defaults`), without the origin map.
    fn empty() -> Self {
        Self {
            values: std::collections::BTreeMap::default(),
            dirs: PlatformDirs::default(),
            hermetic: false,
            game_dir: None,
            vsync: true,
            keys: crate::platform::keymap::KeyMap::default(),
            pads: crate::platform::padmap::PadMap::default(),
            save_dir: None,
            font: None,
            soundfont: None,
            seed: None,
            stage: None,
            stage_frame: 0,
            player: None,
            rank: None,
            power: None,
            continues: 0,
            ending: None,
            replay: None,
            replay_speed: 0,
            replay_save: None,
            input: None,
            invuln: false,
            unlock: false,
            enemy_dmg: 0,
            bomb: None,
            clrd: None,
            screen_fx: None,
            shot: None,
            shot_size: None,
            turbo: 0,
            present_hz: None,
            slot_test: None,
            anm: None,
            anm_int: Vec::new(),
            anm_pos: Vec::new(),
            anm_mode: None,
            se_log: false,
            drawlog: None,
            result_shots: Vec::new(),
            session_rng: None,
            session_dump: None,
            session_pb: false,
            bdump: false,
            idump: false,
            edump: None,
        }
    }
}

// Empty means off: a cleared env var (`TH08_INVULN=`) never turns a switch on. `--switch` alone is
// clap's "on".
pub fn parse_bool(v: &str) -> Result<bool, String> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Ok(true),
        "" | "0" | "false" | "off" | "no" => Ok(false),
        _ => Err("expected 1/0, true/false or on/off".into()),
    }
}

fn num<T: std::str::FromStr>(v: &str) -> Result<T, String> {
    v.trim()
        .parse()
        .map_err(|_| format!("expected a {}", std::any::type_name::<T>()))
}

fn list<T: std::str::FromStr>(v: &str) -> Result<Vec<T>, String> {
    v.split(',').map(num).collect()
}

fn pair<A: std::str::FromStr, B: std::str::FromStr>(v: &str, sep: char) -> Result<(A, B), String> {
    let (a, b) = v
        .split_once(sep)
        .ok_or_else(|| format!("expected <a>{sep}<b>"))?;
    Ok((num(a)?, num(b)?))
}

// `0x` hex or decimal u16 (TH08_CLRD masks).
fn mask(t: &str) -> Result<u16, String> {
    let t = t.trim();
    t.strip_prefix("0x")
        .map_or_else(|| t.parse().ok(), |h| u16::from_str_radix(h, 16).ok())
        .ok_or_else(|| format!("{t}: expected a decimal or 0x hex mask"))
}

fn parse_ending(v: &str) -> Result<Ending, String> {
    if v.ends_with(".end") {
        return Ok(Ending::File(v.to_string()));
    }
    let (n, k) = v.split_at(v.len().saturating_sub(1));
    let shot: u8 = n
        .parse()
        .map_err(|_| "expected <shot><a|b|c> or a .end file".to_string())?;
    Ok(Ending::Kind {
        shot,
        kind: k.chars().next().unwrap_or('b'),
    })
}

// A Keyboard row: the keys of game input `INPUTS[$i]`.
macro_rules! key_entry {
    ($i:literal, $env:literal, $help:literal) => {
        Entry {
            key: crate::platform::keymap::INPUTS[$i].key,
            env: $env,
            kind: Kind::Text("KEY[,KEY…] | none"),
            default: crate::platform::keymap::INPUTS[$i].default,
            group: Group::Keyboard,
            audience: Audience::Player,
            help: $help,
            set: |s, v| s.keys.set($i, v),
        }
    };
}

// A Gamepad row: the pad buttons of game input `padmap::INPUTS[$i]`.
macro_rules! pad_entry {
    ($i:literal, $env:literal, $help:literal) => {
        Entry {
            key: crate::platform::padmap::INPUTS[$i].key,
            env: $env,
            kind: Kind::Text("BUTTON[,BUTTON…] | none"),
            default: crate::platform::padmap::INPUTS[$i].default,
            group: Group::Gamepad,
            audience: Audience::Player,
            help: $help,
            set: |s, v| s.pads.set($i, v),
        }
    };
}

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "game_dir",
        env: "TH08_DIR",
        kind: Kind::Path,
        default: "",
        group: Group::GameData,
        audience: Audience::Player,
        help: "game folder with th08.dat and thbgm.dat (also the first plain argument)",
        set: |s, v| {
            s.game_dir = Some(PathBuf::from(v));
            Ok(())
        },
    },
    // Choices: follow, ja, then the language codes of installed local packs.
    Entry {
        key: "vsync",
        env: "TH08_VSYNC",
        kind: Kind::Bool,
        default: "on",
        group: Group::Display,
        audience: Audience::Player,
        help: "present with vsync (default on); on displays below 60 Hz logic still runs at 60 frames per second",
        set: |s, v| {
            s.vsync = parse_bool(v)?;
            Ok(())
        },
    },
    key_entry!(
        0,
        "TH08_KEY_UP",
        "keys for up: W3C key names such as ArrowUp, KeyW or Numpad8, comma-separated, or none"
    ),
    key_entry!(
        1,
        "TH08_KEY_DOWN",
        "keys for down (key names, comma-separated, or none)"
    ),
    key_entry!(
        2,
        "TH08_KEY_LEFT",
        "keys for left (key names, comma-separated, or none)"
    ),
    key_entry!(
        3,
        "TH08_KEY_RIGHT",
        "keys for right (key names, comma-separated, or none)"
    ),
    key_entry!(
        4,
        "TH08_KEY_SHOT",
        "keys for shot (key names, comma-separated, or none)"
    ),
    key_entry!(
        5,
        "TH08_KEY_BOMB",
        "keys for bomb (key names, comma-separated, or none)"
    ),
    key_entry!(
        6,
        "TH08_KEY_FOCUS",
        "keys for focus (key names, comma-separated, or none)"
    ),
    key_entry!(
        7,
        "TH08_KEY_PAUSE",
        "keys for pause (key names, comma-separated, or none)"
    ),
    key_entry!(
        8,
        "TH08_KEY_SKIP",
        "keys for skip (key names, comma-separated, or none)"
    ),
    key_entry!(
        9,
        "TH08_KEY_ENTER",
        "keys for enter (key names, comma-separated, or none)"
    ),
    key_entry!(
        10,
        "TH08_KEY_QUIT",
        "keys for the pause menu's quit shortcut (key names, comma-separated, or none)"
    ),
    key_entry!(
        11,
        "TH08_KEY_RETRY",
        "keys for the pause menu's retry shortcut (key names, comma-separated, or none)"
    ),
    pad_entry!(
        0,
        "TH08_PAD_SHOT",
        "pad buttons for shot: South, East, West, North, LeftTrigger, RightTrigger, LeftTrigger2, RightTrigger2, Start, LeftThumb, RightThumb, LeftZ, RightZ or RightStickUp / Down / Left / Right, comma-separated, or none; any row off its default replaces th08.cfg's pad config"
    ),
    pad_entry!(
        1,
        "TH08_PAD_BOMB",
        "pad buttons for bomb (button names, comma-separated, or none)"
    ),
    pad_entry!(
        2,
        "TH08_PAD_FOCUS",
        "pad buttons for focus (button names, comma-separated, or none)"
    ),
    pad_entry!(
        3,
        "TH08_PAD_PAUSE",
        "pad buttons for pause (button names, comma-separated, or none)"
    ),
    pad_entry!(
        4,
        "TH08_PAD_SKIP",
        "pad buttons for skip (button names, comma-separated, or none)"
    ),
    pad_entry!(
        5,
        "TH08_PAD_ENTER",
        "pad buttons for enter (button names, comma-separated, or none)"
    ),
    pad_entry!(
        6,
        "TH08_PAD_QUIT",
        "pad buttons for the pause menu's quit shortcut (button names, comma-separated, or none)"
    ),
    pad_entry!(
        7,
        "TH08_PAD_RETRY",
        "pad buttons for the pause menu's retry shortcut (button names, comma-separated, or none)"
    ),
    Entry {
        key: "save_dir",
        env: "TH08_SAVE_DIR",
        kind: Kind::Path,
        default: "",
        group: Group::GameData,
        audience: Audience::Player,
        help: "where score.dat and replays are saved (default: the port config dir)",
        set: |s, v| {
            s.save_dir = Some(PathBuf::from(v));
            Ok(())
        },
    },
    Entry {
        key: "font",
        env: "TH08_FONT",
        kind: Kind::File,
        default: "",
        group: Group::GameData,
        audience: Audience::Player,
        help: "Japanese font for dialogue text (native)",
        set: |s, v| {
            s.font = Some(v.to_string());
            Ok(())
        },
    },
    Entry {
        key: "soundfont",
        env: "TH08_SOUNDFONT",
        kind: Kind::File,
        default: "",
        group: Group::GameData,
        audience: Audience::Player,
        help: "General MIDI SoundFont (.sf2) for music mode MIDI (native; default: system soundfonts dirs)",
        set: |s, v| {
            s.soundfont = Some(PathBuf::from(v));
            Ok(())
        },
    },
    Entry {
        key: "seed",
        env: "TH08_SEED",
        kind: Kind::Int { min: 0, max: 65535 },
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "fixed boot RNG seed (0-65535)",
        set: |s, v| {
            s.seed = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "stage",
        env: "TH08_STAGE",
        kind: Kind::Enum(&["1", "2", "3", "4a", "4b", "5", "6a", "6b", "ex"]),
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "start a game at that stage (also stageN[.std], idx:N)",
        set: |s, v| {
            s.stage = Some(crate::core::stage::parse_stage_arg(v).ok_or("unknown stage")?);
            Ok(())
        },
    },
    Entry {
        key: "stage_frame",
        env: "TH08_STAGE_FRAME",
        kind: Kind::Int { min: 0, max: U32 },
        default: "0",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "fast-forward the stage n frames on its first calc",
        set: |s, v| {
            s.stage_frame = num(v)?;
            Ok(())
        },
    },
    Entry {
        key: "player",
        env: "TH08_PLAYER",
        kind: Kind::Enum(&[
            "reimu&yukari",
            "marisa&alice",
            "sakuya&remilia",
            "youmu&yuyuko",
            "reimu",
            "yukari",
            "marisa",
            "alice",
            "sakuya",
            "remilia",
            "youmu",
            "yuyuko",
        ]),
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "shot type 0-11 or a name (reimu&yukari, ry, marisa, ...) for --stage/--ending",
        set: |s, v| {
            s.player = Some(crate::core::player::parse_shot(v).ok_or("unknown shot type")?);
            Ok(())
        },
    },
    Entry {
        key: "rank",
        env: "TH08_RANK",
        kind: Kind::Enum(&["easy", "normal", "hard", "lunatic", "extra"]),
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "difficulty for --stage/--ending (also e/n/h/l/x, 0-4)",
        set: |s, v| {
            s.rank = Some(crate::core::enemy::parse_difficulty(v).ok_or("unknown difficulty")?);
            Ok(())
        },
    },
    Entry {
        key: "power",
        env: "TH08_POWER",
        kind: Kind::Int { min: 0, max: 128 },
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "player power at the first stage",
        set: |s, v| {
            s.power = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "continues",
        env: "TH08_CONTINUES",
        kind: Kind::Int { min: 0, max: 255 },
        default: "0",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "continues used, for --ending",
        set: |s, v| {
            s.continues = num(v)?;
            Ok(())
        },
    },
    Entry {
        key: "ending",
        env: "TH08_ENDING",
        kind: Kind::Text("<shot><a|b|c> | FILE.end"),
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "start an ending: <shot><a|b|c> (bad / good 6A / good 6B) or a .end file",
        set: |s, v| {
            s.ending = Some(parse_ending(v)?);
            Ok(())
        },
    },
    Entry {
        key: "replay",
        env: "TH08_REPLAY",
        kind: Kind::Text("FILE | demo0-3"),
        default: "",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "play a replay file or an attract demo",
        set: |s, v| {
            s.replay = Some(v.to_string());
            Ok(())
        },
    },
    Entry {
        key: "replay_speed",
        env: "TH08_REPLAY_SPEED",
        kind: Kind::Int { min: 0, max: 2 },
        default: "0",
        group: Group::StartGame,
        audience: Audience::Dev,
        help: "replay playback speed",
        set: |s, v| {
            s.replay_speed = num(v)?;
            Ok(())
        },
    },
    Entry {
        key: "replay_save",
        env: "TH08_REPLAY_SAVE",
        kind: Kind::Int { min: 1, max: 15 },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "save the recording to that replay slot when the game ends",
        set: |s, v| {
            s.replay_save = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "input",
        env: "TH08_INPUT",
        kind: Kind::Text("FILE | frames:mask,..."),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "input script file or inline `frames:mask,...`",
        set: |s, v| {
            s.input = Some(v.to_string());
            Ok(())
        },
    },
    Entry {
        key: "invuln",
        env: "TH08_INVULN",
        kind: Kind::Bool,
        default: "off",
        group: Group::Cheats,
        audience: Audience::Dev,
        help: "the player can't die",
        set: |s, v| {
            s.invuln = parse_bool(v)?;
            Ok(())
        },
    },
    Entry {
        key: "unlock",
        env: "TH08_UNLOCK",
        kind: Kind::Bool,
        default: "off",
        group: Group::Cheats,
        audience: Audience::Dev,
        help: "unlock everything in the menus",
        set: |s, v| {
            s.unlock = parse_bool(v)?;
            Ok(())
        },
    },
    Entry {
        key: "enemy_dmg",
        env: "TH08_ENEMY_DMG",
        kind: Kind::Int { min: 0, max: I32 },
        default: "0",
        group: Group::Cheats,
        audience: Audience::Dev,
        help: "damage per frame to every on-screen shootable enemy",
        set: |s, v| {
            s.enemy_dmg = num(v)?;
            Ok(())
        },
    },
    Entry {
        key: "bomb",
        env: "TH08_BOMB",
        kind: Kind::Int { min: 0, max: 4 },
        default: "",
        group: Group::Cheats,
        audience: Audience::Dev,
        help: "force the bomb index (4 = dissolve spell)",
        set: |s, v| {
            let i: usize = num(v)?;
            s.bomb = Some((i <= 4).then_some(i).ok_or("expected 0-4")?);
            Ok(())
        },
    },
    Entry {
        key: "clrd",
        env: "TH08_CLRD",
        kind: Kind::Text("SHOT,ANY[,NC]"),
        default: "",
        group: Group::Cheats,
        audience: Audience::Dev,
        help: "set that shot's clear masks on every difficulty",
        set: |s, v| {
            let m = v.split(',').map(mask).collect::<Result<Vec<_>, _>>()?;
            s.clrd = Some(
                (m.len() >= 2)
                    .then_some(m)
                    .ok_or("expected <shot>,<any>[,<nc>]")?,
            );
            Ok(())
        },
    },
    Entry {
        key: "screen_fx",
        env: "TH08_SCREEN_FX",
        kind: Kind::Text("F:T,P0,P1,P2,P3"),
        default: "",
        group: Group::Cheats,
        audience: Audience::Dev,
        help: "queue screen effect T at game frame F",
        set: |s, v| {
            let n: Vec<i64> = v.split([':', ',']).map(num).collect::<Result<_, _>>()?;
            s.screen_fx = Some(n.try_into().map_err(|_| "expected 6 numbers")?);
            Ok(())
        },
    },
    Entry {
        key: "shot",
        env: "TH08_SHOT",
        kind: Kind::Int { min: 0, max: I64 },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "save /tmp/th08_shot.png at that frame and exit",
        set: |s, v| {
            s.shot = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "shot_size",
        env: "TH08_SHOT_SIZE",
        kind: Kind::Text("WxH"),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "send --shot through the window's scaling blit at that size",
        set: |s, v| {
            s.shot_size = Some(pair(v, 'x')?);
            Ok(())
        },
    },
    Entry {
        key: "turbo",
        env: "TH08_TURBO",
        kind: Kind::Int { min: 0, max: U32 },
        default: "0",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "N logic frames per drawn frame, no frame pacing",
        set: |s, v| {
            s.turbo = num(v)?;
            Ok(())
        },
    },
    Entry {
        key: "present_hz",
        env: "TH08_PRESENT_HZ",
        kind: Kind::Int { min: 1, max: 240 },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "each present waits for the next tick of an N Hz grid (test pacing on slow displays); pace is logged",
        set: |s, v| {
            s.present_hz = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "slot_test",
        env: "TH08_SLOT_TEST",
        kind: Kind::Int { min: 0, max: I32 },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "draw that ANM slot's sprites in a grid",
        set: |s, v| {
            s.slot_test = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "anm",
        env: "TH08_ANM",
        kind: Kind::Text("FILE:SCRIPTS[:pf]"),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "run ANM scripts live instead of the game",
        set: |s, v| {
            s.anm = Some(v.to_string());
            Ok(())
        },
    },
    Entry {
        key: "anm_int",
        env: "TH08_ANM_INT",
        kind: Kind::Text("F:ID,..."),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "--anm interrupts at those frames",
        set: |s, v| {
            s.anm_int = v
                .split(',')
                .map(|p| pair(p, ':'))
                .collect::<Result<_, _>>()?;
            Ok(())
        },
    },
    Entry {
        key: "anm_pos",
        env: "TH08_ANM_POS",
        kind: Kind::Text("X,Y[,DX]"),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "--anm VM i at (x + i*dx, y)",
        set: |s, v| {
            s.anm_pos = list(v)?;
            Ok(())
        },
    },
    Entry {
        key: "anm_mode",
        env: "TH08_ANM_MODE",
        kind: Kind::Int {
            min: I32_MIN,
            max: I32,
        },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "--anm forced draw mode",
        set: |s, v| {
            s.anm_mode = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "se_log",
        env: "TH08_SE_LOG",
        kind: Kind::Bool,
        default: "off",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "log each frame's flushed sound effect ids",
        set: |s, v| {
            s.se_log = parse_bool(v)?;
            Ok(())
        },
    },
    Entry {
        key: "drawlog",
        env: "TH08_DRAWLOG",
        kind: Kind::Text("PATH[,A-B | ,dA-B]"),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "write a plain-text draw log: <path>[,from-to] (.xz logs: session / drawrun tools)",
        set: |s, v| {
            s.drawlog = Some(v.to_string());
            Ok(())
        },
    },
    Entry {
        key: "result_shots",
        env: "TH08_RESULT_SHOTS",
        kind: Kind::Text("K,..."),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "tests: result-screen screenshots at those frames",
        set: |s, v| {
            s.result_shots = list(v)?;
            Ok(())
        },
    },
    Entry {
        key: "session_rng",
        env: "TH08_SESSION_RNG",
        kind: Kind::Int {
            min: I64_MIN,
            max: I64,
        },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "session tool: RNG call sites of that menu frame",
        set: |s, v| {
            s.session_rng = Some(num(v)?);
            Ok(())
        },
    },
    Entry {
        key: "session_dump",
        env: "TH08_SESSION_DUMP",
        kind: Kind::Text("A-B"),
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "session tool: player and items after each calc of menu frames A..B",
        set: |s, v| {
            s.session_dump = Some(pair(v, '-')?);
            Ok(())
        },
    },
    Entry {
        key: "session_pb",
        env: "TH08_SESSION_PB",
        kind: Kind::Bool,
        default: "off",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "session tool: also dump player bullets",
        set: |s, v| {
            s.session_pb = parse_bool(v)?;
            Ok(())
        },
    },
    Entry {
        key: "bdump",
        env: "TH08_BDUMP",
        kind: Kind::Bool,
        default: "off",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "demosync tool: enemies and bullets per frame",
        set: |s, v| {
            s.bdump = parse_bool(v)?;
            Ok(())
        },
    },
    Entry {
        key: "idump",
        env: "TH08_IDUMP",
        kind: Kind::Bool,
        default: "off",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "demosync tool: player and items per frame",
        set: |s, v| {
            s.idump = parse_bool(v)?;
            Ok(())
        },
    },
    Entry {
        key: "edump",
        env: "TH08_EDUMP",
        kind: Kind::Int { min: 0, max: 255 },
        default: "",
        group: Group::Tools,
        audience: Audience::Dev,
        help: "demosync tool: effects of that type per frame",
        set: |s, v| {
            s.edump = Some(num(v)?);
            Ok(())
        },
    },
];

pub fn find(name: &str) -> Option<&'static Entry> {
    let n = name.replace('-', "_").to_ascii_lowercase();
    ENTRIES.iter().find(|s| s.key == n || s.url() == n)
}

impl Settings {
    // One value from `origin`; a bad value is logged and the previous one kept. Empty = unset, except booleans (off).
    fn apply(&mut self, origin: Origin, name: &str, sw: &Entry, v: &str) {
        let v = match v.trim() {
            "" if sw.is_bool() => "off",
            "" => return,
            v => v,
        };
        match sw.parse_into(self, v) {
            Ok(()) => {
                self.values.insert(sw.key, (v.to_string(), origin));
            }
            Err(e) if origin == Origin::PortCfg => {
                log::warn!("{} {name}={v}: {e}; ignored", origin_name(origin));
            }
            Err(e) => log::error!("{} {name}={v}: {e}; ignored", origin_name(origin)),
        }
    }

    // Sets one entry by key without writing port.cfg.
    pub fn set_from(&mut self, origin: Origin, key: &str, v: &str) -> Result<(), String> {
        let e = find(key).ok_or_else(|| format!("unknown setting {key}"))?;
        e.parse_into(self, v.trim())?;
        self.values.insert(e.key, (v.trim().to_string(), origin));
        Ok(())
    }

    // Current value text of an entry (None = unset).
    pub fn value(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(|v| v.0.as_str())
    }

    pub fn origin(&self, key: &str) -> Origin {
        self.values.get(key).map_or(Origin::Default, |v| v.1)
    }

    // Native: CLI args (without the program name) parsed by the clap command built from `ENTRIES`. `Err` = clap's
    // help/version output or a parse error (`Error::exit` prints it with the right exit code).
    pub fn from_args(
        dirs: PlatformDirs,
        args: impl IntoIterator<Item = String>,
    ) -> Result<Self, clap::Error> {
        Self::from_args_over(Self::from_environment(dirs), args)
    }

    // The `th08` game binary: as `from_args`, with port.cfg under env and command line. A tool run (`is_tool_run`)
    // is parsed again without port.cfg and with the tool dirs, as the headless tools are.
    pub fn game_from_args(
        dirs: PlatformDirs,
        args: impl IntoIterator<Item = String>,
    ) -> Result<Self, clap::Error> {
        let args: Vec<String> = args.into_iter().collect();
        let s = Self::from_args_over(Self::game_environment(dirs.clone()), args.clone())?;
        if !s.is_tool_run() {
            return Ok(s);
        }
        Self::from_args_over(Self::from_environment(dirs.tool()), args)
    }

    fn from_args_over(
        mut s: Self,
        args: impl IntoIterator<Item = String>,
    ) -> Result<Self, clap::Error> {
        let m = command(&s.dirs).try_get_matches_from(
            std::iter::once("th08".to_string()).chain(join_bool_values(args)),
        )?;
        // The positional folder first, so a `--game-dir` flag beats it.
        if let Some(v) = m.get_one::<String>(POS_DIR) {
            s.apply(Origin::Cli, "game dir", find("game_dir").unwrap(), v);
        }
        let mut cli: Vec<(usize, &'static Entry, String)> = Vec::new();
        for e in ENTRIES {
            if let (Some(i), Some(v)) = (m.index_of(e.key), m.get_one::<String>(e.key)) {
                cli.push((i, e, v.clone()));
            }
            // Only booleans have a `--no-x` arg; clap's debug build panics on an unknown id.
            if let Some(i) = e
                .is_bool()
                .then(|| m.index_of(&no_id(e)))
                .flatten()
                .filter(|_| m.get_flag(&no_id(e)))
            {
                cli.push((i, e, "off".into()));
            }
        }
        // Last on the command line wins (`--no-x --x`).
        cli.sort_by_key(|c| c.0);
        for (_, e, v) in cli {
            s.apply(Origin::Cli, e.key, e, &v);
        }
        Ok(s)
    }

    // The switches the game core reads (`Ctx::core`); the rest stays host / tool side.
    pub fn core(&self) -> crate::core::coreconfig::CoreConfig {
        crate::core::coreconfig::CoreConfig {
            seed: self.seed,
            stage: self.stage,
            stage_frame: self.stage_frame,
            player: self.player,
            rank: self.rank,
            power: self.power,
            continues: self.continues,
            ending: self.ending.clone(),
            replay: self.replay.clone(),
            replay_speed: self.replay_speed,
            replay_save: self.replay_save,
            input: self.input.clone(),
            invuln: self.invuln,
            unlock: self.unlock,
            enemy_dmg: self.enemy_dmg,
            bomb: self.bomb,
            clrd: self.clrd.clone(),
            screen_fx: self.screen_fx,
            slot_test: self.slot_test,
            anm: self.anm.clone(),
            anm_int: self.anm_int.clone(),
            anm_pos: self.anm_pos.clone(),
            anm_mode: self.anm_mode,
            se_log: self.se_log,
            font: self.font.clone(),
        }
    }

    // Port save storage (`Ctx::host`): `TH08_SAVE_DIR`, else the entry point's save dir (desktop: config dir, else
    // next to the binary).
    pub fn storage(&self) -> crate::platform::Storage {
        let dir = self.storage_dir();
        crate::platform::Storage::new(dir)
    }

    pub fn storage_dir(&self) -> Option<PathBuf> {
        self.save_dir.clone().or_else(|| self.dirs.save.clone())
    }

    // The game window's host: keyboard, gamepads, the save storage.
    pub fn app_host(&self) -> Box<dyn crate::core::host::Host> {
        Box::new(crate::platform::AppHost::new(
            self.storage(),
            &self.keys,
            &self.pads,
        ))
    }

    // Audio output for `audio::Audio`: port volume, buffer size and the MIDI SoundFont lookup (`soundfont`, then the platform's soundfont dirs).
    pub fn audio(&self) -> crate::audio::audio::AudioConfig {
        crate::audio::audio::AudioConfig {
            soundfont: self.soundfont.clone(),
            soundfont_dirs: self.dirs.soundfonts.clone(),
        }
    }

    // Tools and tests: the headless IO bundle for `Ctx::load_with`: `renderer`, a real `audio::Audio` over `source`
    // (its SoundFont probe sets `midi_ready` as in the game), `tool_host`, no draw log.
    pub fn tool_io(
        &self,
        renderer: impl crate::core::drawlist::Renderer + 'static,
        source: &crate::core::assets::Source,
    ) -> crate::core::game::Io {
        let renderer: Box<dyn crate::core::drawlist::Renderer> = Box::new(renderer);
        crate::core::game::Io {
            renderer,
            audio: Box::new(crate::audio::audio::Audio::new(source.clone(), self.audio())),
            host: self.tool_host(),
            drawlog: None,
        }
    }

    // Tools and tests: no devices, scripted / recorded input (`platform::ToolHost`).
    pub fn tool_host(&self) -> Box<dyn crate::core::host::Host> {
        Box::new(crate::platform::ToolHost::new(self.storage()))
    }

    // Scripted / headless runs of the th08 binary (screenshot, draw log, input script, anm viewer, slot test).
    pub fn is_tool_run(&self) -> bool {
        self.shot.is_some()
            || self.drawlog.is_some()
            || self.input.is_some()
            || self.anm.is_some()
            || self.slot_test.is_some()
    }

    // Defaults < env vars: tests and tools never read the user's port.cfg.
    pub fn from_environment(dirs: PlatformDirs) -> Self {
        Self {
            dirs,
            hermetic: true,
            ..Self::default()
        }
        .with_env()
    }

    // Whether the game loads and writes the save files (score.dat, th08.cfg, replays): a tool run only with an
    // explicit `save_dir`.
    pub fn uses_saves(&self) -> bool {
        !self.hermetic || self.save_dir.is_some()
    }

    // Cheats rows not at their default (keys); any one keeps score.dat and replays from being written.
    pub fn active_cheats(&self) -> Vec<&'static str> {
        [
            ("invuln", self.invuln),
            ("unlock", self.unlock),
            ("enemy_dmg", self.enemy_dmg != 0),
            ("bomb", self.bomb.is_some()),
            ("clrd", self.clrd.is_some()),
            ("screen_fx", self.screen_fx.is_some()),
        ]
        .into_iter()
        .filter_map(|(k, on)| on.then_some(k))
        .collect()
    }

    // The game: defaults < port.cfg < env vars.
    pub fn game_environment(dirs: PlatformDirs) -> Self {
        let mut s = Self {
            dirs,
            ..Self::default()
        };
        for (k, v) in read_port_cfg(&s.dirs) {
            match find(&k) {
                // Developer rows are never saved; a stale or hand-written one would silently turn on a cheat.
                Some(sw) if sw.audience == Audience::Dev => {
                    log::warn!(
                        "port.cfg: developer setting {k} ignored (use --{k} or {})",
                        sw.env
                    );
                }
                Some(sw) => {
                    let v = cfg_path(sw, &v, s.dirs.config.as_deref());
                    s.apply(Origin::PortCfg, &k, sw, &v);
                }
                // A newer build's key: kept in the file for that build.
                None => log::info!("port.cfg: unknown key {k} ignored"),
            }
        }
        s.with_env()
    }

    fn with_env(mut self) -> Self {
        for sw in ENTRIES {
            if let Some(v) = env_value(sw) {
                self.apply(Origin::Env, sw.env, sw, &v);
            }
        }
        let cheats = self.active_cheats();
        if cheats.iter().any(|k| self.origin(k) == Origin::Env) {
            log::warn!(
                "{} cheats on: {}",
                origin_name(Origin::Env),
                cheats.join(", ")
            );
        }
        self
    }
}

fn origin_name(o: Origin) -> &'static str {
    match o {
        Origin::Default => "default",
        Origin::PortCfg => "port.cfg:",
        Origin::Env => "env:",
        Origin::Cli => "command line:",
    }
}

fn env_value(sw: &Entry) -> Option<String> {
    std::env::var(sw.env).ok()
}


const POS_DIR: &str = "game dir";

fn no_id(e: &Entry) -> String {
    format!("no-{}", e.key)
}

// Validates a CLI value with the entry's own table parser (kind range/choices plus aliases such as `idx:N`).
#[derive(Clone)]
struct EntryParser(&'static Entry);

impl clap::builder::TypedValueParser for EntryParser {
    type Value = String;

    fn parse_ref(
        &self,
        cmd: &clap::Command,
        arg: Option<&clap::Arg>,
        v: &std::ffi::OsStr,
    ) -> Result<String, clap::Error> {
        let v = v
            .to_str()
            .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::InvalidUtf8).with_cmd(cmd))?;
        self.0.check(v).map(|_| v.to_string()).map_err(|msg| {
            let name = arg.map_or(self.0.key.to_string(), ToString::to_string);
            clap::Error::raw(
                clap::error::ErrorKind::ValueValidation,
                format!("invalid value '{v}' for '{name}': {msg}\n"),
            )
            .with_cmd(cmd)
        })
    }

    fn possible_values(
        &self,
    ) -> Option<Box<dyn Iterator<Item = clap::builder::PossibleValue> + '_>> {
        match self.0.kind {
            Kind::Enum(c) if c.len() <= 9 => Some(Box::new(
                c.iter().map(|&v| clap::builder::PossibleValue::new(v)),
            )),
            _ => None,
        }
    }
}

// clap cannot let an optional flag value depend on the next word, so `--bool on` is joined to `--bool=on` first
// (a boolean takes the next word only if it is an on/off value; else `--bool` alone = on).
fn join_bool_values(args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut it = args.into_iter().peekable();
    while let Some(a) = it.next() {
        let is_bool_flag = a
            .strip_prefix("--")
            .filter(|f| !f.contains('='))
            .and_then(find)
            .is_some_and(Entry::is_bool);
        match it.peek() {
            Some(n) if is_bool_flag && !n.trim().is_empty() && parse_bool(n).is_ok() => {
                let n = it.next().unwrap();
                out.push(format!("{a}={n}"));
            }
            _ => out.push(a),
        }
    }
    out
}

// The `th08` command line, one flag per `ENTRIES` row (`--key`, `--k_e_y` and the former URL name as CLI aliases), grouped by
// `Group` in `--help`.
pub fn command(dirs: &PlatformDirs) -> clap::Command {
    use clap::{Arg, ArgAction, Command};
    let mut cmd = Command::new("th08")
        .about("東方永夜抄 ～ Imperishable Night engine port")
        .args_override_self(true)
        .after_help(format!(
            "Each switch is also an env var (shown) and a\n\
             `key = value` line in port.cfg. Priority: command line > env > port.cfg > default.\n\
             Booleans take 1/0, true/false or on/off; `--switch` alone means on, `--no-switch` off.\n\
             In the game: F11 or Alt+Enter toggles fullscreen.\n\
             port.cfg: {}{}",
            dirs.port_cfg().map_or("(no config dir)".into(), |p| p.display().to_string()),
            if cfg!(debug_assertions) {
                "\nDebug build: TH08_DEVICE_LOSS=<n> destroys the GPU device at the n-th present (recovery test)."
            } else {
                ""
            }
        ))
        .arg(
            Arg::new(POS_DIR)
                .value_name("GAME DIR")
                .help("game folder (same as --game-dir)")
                .value_parser(EntryParser(find("game_dir").unwrap())),
        );
    for e in ENTRIES {
        let long = e.key.replace('_', "-");
        let def = match e.default {
            "" => String::new(),
            d => format!(", default {d}"),
        };
        let mut arg = Arg::new(e.key)
            .long(long.clone())
            .help(format!("{} ({}{def})", e.help, e.env))
            .help_heading(e.group.title())
            .action(ArgAction::Set)
            .value_parser(EntryParser(e));
        let mut aliases = vec![e.key.to_string(), e.url(), e.url().replace('_', "-")];
        aliases.sort();
        aliases.dedup();
        for a in aliases.into_iter().filter(|a| *a != long) {
            arg = arg.alias(a);
        }
        arg = match e.kind {
            Kind::Bool => arg
                .num_args(0..=1)
                .require_equals(true)
                .default_missing_value("on")
                .value_name("on|off"),
            Kind::Enum(_) => arg.value_name(e.key.to_uppercase()),
            _ => arg.value_name(e.hint()),
        };
        cmd = cmd.arg(arg);
        if e.is_bool() {
            cmd = cmd.arg(
                Arg::new(no_id(e))
                    .long(format!("no-{long}"))
                    .alias(format!("no_{}", e.key))
                    .action(ArgAction::SetTrue)
                    .hide(true),
            );
        }
    }
    cmd
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

// Defaults + env vars, never port.cfg, with the tool dirs: no config dir, saves only in an explicit `save_dir`.
// Used by tools and tests only; the entry points pass their `Settings` down.
pub fn get() -> &'static Settings {
    SETTINGS.get_or_init(|| Settings::from_environment(default_dirs().tool()))
}

fn default_dirs() -> PlatformDirs {
    crate::startup::desktop_dirs()
}


// Tests and tools: the game directory (TH08_DIR only).
pub fn test_game_dir() -> Option<PathBuf> {
    get().game_dir.clone()
}

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

// `key = value` lines; `#` comments and blank lines skipped.
fn parse_port_cfg(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            if let Some((k, v)) = l.split_once('=') {
                Some((k.trim().to_string(), v.trim().to_string()))
            } else {
                log::warn!("port.cfg: line {l:?} is not `key = value`; ignored");
                None
            }
        })
        .collect()
}

// port.cfg as text: None = no file; a non-UTF-8 file is decoded lossily (Ok(Some((text, false)))).
fn read_cfg_text(path: &std::path::Path) -> Result<Option<(String, bool)>, String> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(match String::from_utf8(b) {
            Ok(t) => (t, true),
            Err(e) => {
                log::warn!(
                    "{}: not UTF-8; read with the bad bytes replaced",
                    path.display()
                );
                (String::from_utf8_lossy(e.as_bytes()).into_owned(), false)
            }
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn read_port_cfg(dirs: &PlatformDirs) -> Vec<(String, String)> {
    let Some(p) = dirs.port_cfg() else {
        return Vec::new();
    };
    match read_cfg_text(&p) {
        Ok(t) => t.map(|(t, _)| parse_port_cfg(&t)).unwrap_or_default(),
        Err(e) => {
            log::warn!("{e}; settings from port.cfg not applied");
            Vec::new()
        }
    }
}


// A port.cfg path relative to the config dir, as the file may be read from any working directory; CLI and env paths
// stay relative to the working directory.
fn cfg_path(e: &Entry, v: &str, config: Option<&std::path::Path>) -> String {
    let rel = !v.trim().is_empty() && std::path::Path::new(v.trim()).is_relative();
    match config {
        Some(c) if rel && matches!(e.kind, Kind::Path | Kind::File) => {
            c.join(v.trim()).to_string_lossy().into_owned()
        }
        _ => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `Settings::empty()` (the parse scratch) must already hold every table default, so `Entry.default` is the one
    // source: applying an entry's default to `empty()` changes nothing but the origin map.
    #[test]
    fn empty_holds_table_defaults() {
        let plain = |mut s: Settings| {
            s.values.clear();
            format!("{s:?}")
        };
        let empty = plain(Settings::empty());
        let differ: Vec<_> = ENTRIES
            .iter()
            .filter(|e| !e.default.is_empty())
            .filter(|e| {
                let mut s = Settings::empty();
                s.apply(Origin::Default, e.key, e, e.default);
                plain(s) != empty
            })
            .map(|e| (e.key, e.default))
            .collect();
        assert!(
            differ.is_empty(),
            "Settings::empty() differs from the table default of {differ:?}"
        );
    }

    fn args(a: &[&str]) -> Settings {
        Settings::from_args(PlatformDirs::default(), a.iter().map(ToString::to_string)).unwrap()
    }

    #[test]
    fn cli_flags() {
        let s = args(&[
            "/g",
            "--stage",
            "4a",
            "--player=3",
            "--invuln",
            "--unlock",
            "off",
            "--shot-size",
            "800x600",
            "--ending",
            "7c",
        ]);
        assert_eq!(s.game_dir, Some(PathBuf::from("/g")));
        assert_eq!(s.origin("game_dir"), Origin::Cli);
        assert_eq!(s.stage, Some(3));
        assert_eq!(s.player, Some(3));
        assert!(s.invuln && !s.unlock);
        assert_eq!(s.shot_size, Some((800, 600)));
        assert_eq!(s.ending, Some(Ending::Kind { shot: 7, kind: 'c' }));
        assert!(Settings::from_args(PlatformDirs::default(), ["--help".to_string()]).is_err());
        let bad = |a: &[&str]| {
            Settings::from_args(PlatformDirs::default(), a.iter().map(ToString::to_string)).is_err()
        };
        assert!(
            bad(&["--bogus"])
                && bad(&["--stage"])
                && bad(&["--stage", "9z"])
        );
        let s = args(&[
            "--se_log",
            "--stage_frame=60",
            "--dir",
            "/d",
            "--game-dir",
            "/e",
        ]);
        assert!(s.se_log && s.stage_frame == 60 && s.game_dir == Some(PathBuf::from("/e")));
        assert!(
            args(&["--vsync", "0", "/g"])
                .game_dir
                .is_some()
        );
        assert!(!args(&["--vsync", "0"]).vsync && args(&["--vsync", "/g"]).vsync);
    }

    #[test]
    fn values() {
        let mut s = Settings::default();
        let set = |s: &mut Settings, k: &str, v: &str| s.apply(Origin::Cli, k, find(k).unwrap(), v);
        set(&mut s, "screen_fx", "100:3,1,2,3,-4");
        assert_eq!(s.screen_fx, Some([100, 3, 1, 2, 3, -4]));
        set(&mut s, "clrd", "3,0x8000");
        assert_eq!(s.clrd, Some(vec![3, 0x8000]));
        set(&mut s, "anm_int", "10:2,20:3");
        assert_eq!(s.anm_int, vec![(10, 2), (20, 3)]);
        set(&mut s, "turbo", "x");
        assert_eq!(s.turbo, 0);
        set(&mut s, "se_log", "on");
        set(&mut s, "se_log", "");
        assert!(!s.se_log);
        assert_eq!(s.value("se_log"), Some("off"));
        assert!(find("stage-frame").is_some() && find("dir").is_some());
    }

    // Only explicit truthy text turns a switch on; empty and the off words are off.
    #[test]
    fn bool_values() {
        for v in ["1", "true", "On", " yes "] {
            assert_eq!(parse_bool(v), Ok(true), "{v:?}");
        }
        for v in ["", " ", "0", "false", "OFF", "no"] {
            assert_eq!(parse_bool(v), Ok(false), "{v:?}");
        }
        assert!(parse_bool("2").is_err() && parse_bool("enabled").is_err());
        for e in ENTRIES.iter().filter(|e| e.is_bool()) {
            let mut s = Settings::default();
            s.apply(Origin::Env, e.env, e, "on");
            s.apply(Origin::Env, e.env, e, "");
            assert_eq!(s.value(e.key), Some("off"), "{}", e.key);
            assert_eq!(s.origin(e.key), Origin::Env);
        }
        let s = args(&["--invuln", "--unlock="]);
        assert!(s.invuln && !s.unlock);
    }

    // `active_cheats` covers exactly the Cheats rows, each only when off its default.
    #[test]
    fn cheat_rows() {
        let mut s = Settings::default();
        assert!(s.active_cheats().is_empty() && s.uses_saves());
        let cheats: Vec<&str> = ENTRIES
            .iter()
            .filter(|e| e.group == Group::Cheats)
            .map(|e| e.key)
            .collect();
        let on = [
            ("invuln", "1"),
            ("unlock", "on"),
            ("enemy_dmg", "5"),
            ("bomb", "4"),
            ("clrd", "3,0x8000"),
            ("screen_fx", "1:2,0,0,0,0"),
        ];
        assert_eq!(on.map(|c| c.0).to_vec(), cheats);
        for (k, v) in on {
            let mut one = Settings::default();
            one.set_from(Origin::Env, k, v).unwrap();
            assert_eq!(one.active_cheats(), [k]);
            s.set_from(Origin::Cli, k, v).unwrap();
        }
        assert_eq!(s.active_cheats(), cheats);
        s.set_from(Origin::Cli, "invuln", "").unwrap();
        s.set_from(Origin::Cli, "enemy_dmg", "0").unwrap();
        assert!(
            !s.active_cheats().contains(&"invuln") && !s.active_cheats().contains(&"enemy_dmg")
        );
    }

    // A tool run of the game binary reads no port.cfg and has no config or save dir unless `save_dir` is given.
    #[test]
    fn tool_runs_are_hermetic() {
        let root = std::env::temp_dir().join(format!("th08-hermetic-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("port.cfg"), "vsync = off\n").unwrap();
        let dirs = PlatformDirs {
            config: Some(root.clone()),
            save: Some(root.clone()),
            soundfonts: vec![root.join("sf")],
        };
        let game = |a: &[&str]| {
            Settings::game_from_args(dirs.clone(), a.iter().map(ToString::to_string)).unwrap()
        };
        let play = game(&["--stage", "1"]);
        assert!(!play.hermetic && play.uses_saves() && !play.vsync);
        assert_eq!(play.storage_dir(), Some(root.clone()));
        let tool = game(&["--shot", "100", "--input", "x.txt"]);
        assert!(tool.hermetic && !tool.uses_saves());
        assert_eq!((tool.vsync, tool.origin("vsync")), (true, Origin::Default));
        assert_eq!((tool.dirs.config.clone(), tool.storage_dir()), (None, None));
        assert_eq!(tool.dirs.soundfonts, [root.join("sf")]);
        let saves = game(&["--shot", "100", "--save-dir", "/tmp/s"]);
        assert!(saves.uses_saves());
        assert_eq!(saves.storage_dir(), Some(PathBuf::from("/tmp/s")));
        assert_eq!(dirs.clone().tool().port_cfg(), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn values_parse_into_fields() {
        let e = |k| find(k).unwrap();
        let mut s = Settings::default();
        s.set_from(Origin::Cli, "stage", "4a").unwrap();
        s.set_from(Origin::PortCfg, "vsync", "off").unwrap();
        assert_eq!((s.stage, s.vsync), (Some(3), false));
        assert_eq!(s.origin("vsync"), Origin::PortCfg);
        assert!(e("power").check("129").is_err() && e("power").check("128").is_ok());
    }



    // A Shift-JIS port.cfg still applies its ASCII lines, and the first rewrite keeps the original as port.cfg.bak.
    // A Shift-JIS port.cfg still applies its ASCII lines (read-only; the port never rewrites settings).
    #[test]
    fn port_cfg_non_utf8_kept() {
        let d = std::env::temp_dir().join(format!("th08-portcfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let raw = b"# \x93\x8c\x95\xfb\ngame_dir = C:\\\x93\x8c\x95\xfb\nvsync = off\n".to_vec();
        std::fs::write(d.join("port.cfg"), &raw).unwrap();
        let dirs = PlatformDirs { config: Some(d.clone()), ..PlatformDirs::default() };
        assert!(read_port_cfg(&dirs).contains(&("vsync".into(), "off".into())));
        let s = Settings::game_environment(dirs);
        assert!(!s.vsync);
        std::fs::remove_dir_all(&d).unwrap();
    }

    // Keyboard rows: port.cfg round trip into the key map; a bad key name is rejected and leaves the default.
    // Keyboard rows load from port.cfg; a bad key name is rejected and leaves the default.
    #[test]
    fn port_cfg_keys() {
        use winit::keyboard::KeyCode;
        let d = std::env::temp_dir().join(format!("th08-portcfg-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("port.cfg"),
            "key_up = KeyW,ArrowUp\nkey_bomb = none\nkey_shot = Bogus\n",
        )
        .unwrap();
        let dirs = PlatformDirs { config: Some(d.clone()), ..PlatformDirs::default() };
        let s = Settings::game_environment(dirs);
        assert_eq!(s.keys.binds[0], [KeyCode::KeyW, KeyCode::ArrowUp]);
        assert!(s.keys.binds[5].is_empty());
        assert_eq!(s.keys.binds[4], [KeyCode::KeyJ, KeyCode::KeyZ]);
        assert_eq!(s.value("key_up"), Some("KeyW,ArrowUp"));
        assert!(Settings::default().keys == crate::platform::keymap::KeyMap::default());
        assert!(find("key_down").unwrap().check("KeyS,Numpad2").is_ok());
        assert!(find("key_down").unwrap().check("F1").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    // Gamepad rows load from and save to port.cfg; a bad value keeps the default.
    // Gamepad rows load from port.cfg; a bad value keeps the default.
    #[test]
    fn port_cfg_pads() {
        use crate::platform::padmap::{PadMap, RIGHT_Z};
        let d = std::env::temp_dir().join(format!("th08-portcfg-pads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let dirs = PlatformDirs { config: Some(d.clone()), ..PlatformDirs::default() };
        assert!(!Settings::game_environment(dirs.clone()).pads.custom());
        std::fs::write(
            d.join("port.cfg"),
            "pad_shot = RightTrigger2,South\npad_bomb = RightZ\npad_focus = Select\npad_enter = Start\n",
        )
        .unwrap();
        let s = Settings::game_environment(dirs);
        assert_eq!(s.pads.binds[0], [7, 0]);
        assert_eq!(s.pads.binds[1], [RIGHT_Z]);
        assert_eq!(s.pads.binds[2], PadMap::default().binds[2]);
        assert_eq!(s.pads.binds[5], [9]);
        assert!(s.pads.custom());
        assert!(Settings::default().pads == PadMap::default());
        assert!(find("pad_skip").unwrap().check("North,LeftZ").is_ok());
        assert!(find("pad_skip").unwrap().check("DPadUp").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn port_cfg_dev_keys_and_paths() {
        let cfg = Some(std::path::Path::new("/cfg"));
        let e = find("save_dir").unwrap();
        assert_eq!(cfg_path(e, "saves", cfg), "/cfg/saves");
        assert_eq!(cfg_path(e, "/abs", cfg), "/abs");
        assert_eq!(cfg_path(e, "saves", None), "saves");
        assert_eq!(cfg_path(find("font").unwrap(), "f.ttf", cfg), "/cfg/f.ttf");
    }

    #[test]
    fn port_cfg_lines() {
        let v = parse_port_cfg("# c\ngame_dir = /a b/c\n\nvsync=off\nbad\n");
        assert_eq!(
            v,
            vec![
                ("game_dir".into(), "/a b/c".into()),
                ("vsync".into(), "off".into())
            ]
        );
    }

    #[test]
    fn entry_metadata() {
        let mut keys = std::collections::HashSet::new();
        for e in ENTRIES {
            assert!(keys.insert(e.key), "{}: key used twice", e.key);
            assert!(!e.help.is_empty(), "{}: no help", e.key);
            assert_eq!(
                e.audience == Audience::Dev,
                matches!(e.group, Group::StartGame | Group::Cheats | Group::Tools)
            );
        }
    }

}
