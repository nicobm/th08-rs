//! Developer/test switches read from `TH08_*` environment variables. Player configuration is the original
//! `th08.cfg` edited in-game under Options; there is no port.cfg or port-specific settings menu.

use std::path::PathBuf;
use std::sync::OnceLock;

pub use crate::core::coreconfig::Ending;

#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per independent developer switch"
)]
pub struct Settings {
    // Save/config/replay directory: the resolved game data directory for a normal launch. None for headless tools
    // and tests unless they set it explicitly.
    pub save_dir: Option<PathBuf>,
    // Game folder (TH08_DIR or the resolved data directory).
    pub game_dir: Option<PathBuf>,
    pub font: Option<String>,
    pub soundfont: Option<PathBuf>,
    pub soundfont_dirs: Vec<PathBuf>,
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

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn env_bool(name: &str) -> bool {
    env(name).is_some_and(|v| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        )
    })
}

fn env_parse<T: std::str::FromStr>(name: &str) -> Option<T> {
    let v = env(name)?;
    if let Ok(x) = v.parse() {
        Some(x)
    } else {
        log::warn!("{name}={v}: invalid value; ignored");
        None
    }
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

// `0x` hex or decimal u16 (TH08_CLRD masks).
fn parse_mask(t: &str) -> Option<u16> {
    let t = t.trim();
    t.strip_prefix("0x")
        .map_or_else(|| t.parse().ok(), |h| u16::from_str_radix(h, 16).ok())
}

impl Settings {
    // Developer/test switches from the environment.
    pub fn from_env() -> Self {
        let mut s = Self {
            soundfont_dirs: crate::startup::soundfont_dirs(),
            ..Self::default()
        };
        s.game_dir = env("TH08_DIR").map(PathBuf::from);
        s.font = env("TH08_FONT");
        s.soundfont = env("TH08_SOUNDFONT").map(PathBuf::from);
        s.seed = env_parse("TH08_SEED");
        if let Some(v) = env("TH08_STAGE") {
            match crate::core::stage::parse_stage_arg(&v) {
                Some(index) => s.stage = Some(index),
                None => log::warn!("TH08_STAGE={v}: unknown stage; ignored"),
            }
        }
        s.stage_frame = env_parse("TH08_STAGE_FRAME").unwrap_or(0);
        s.player = env_parse("TH08_PLAYER");
        s.rank = env_parse("TH08_RANK");
        s.power = env_parse("TH08_POWER");
        s.continues = env_parse("TH08_CONTINUES").unwrap_or(0);
        if let Some(v) = env("TH08_ENDING") {
            match parse_ending(&v) {
                Ok(e) => s.ending = Some(e),
                Err(e) => log::warn!("TH08_ENDING={v}: {e}; ignored"),
            }
        }
        s.replay = env("TH08_REPLAY");
        s.replay_speed = env_parse("TH08_REPLAY_SPEED").unwrap_or(0);
        s.replay_save = env_parse("TH08_REPLAY_SAVE");
        s.input = env("TH08_INPUT");
        s.invuln = env_bool("TH08_INVULN");
        s.unlock = env_bool("TH08_UNLOCK");
        s.enemy_dmg = env_parse("TH08_ENEMY_DMG").unwrap_or(0);
        if let Some(v) = env_parse::<usize>("TH08_BOMB") {
            if v <= 4 {
                s.bomb = Some(v);
            } else {
                log::warn!("TH08_BOMB={v}: expected 0-4; ignored");
            }
        }
        if let Some(v) = env("TH08_CLRD") {
            let masks: Option<Vec<u16>> = v.split(',').map(parse_mask).collect();
            match masks {
                Some(m) if m.len() >= 2 => s.clrd = Some(m),
                _ => log::warn!("TH08_CLRD={v}: expected <shot>,<any>[,<nc>]; ignored"),
            }
        }
        if let Some(v) = env("TH08_SCREEN_FX") {
            let nums: Option<Vec<i64>> = v.split([':', ',']).map(|p| p.trim().parse().ok()).collect();
            match nums.and_then(|n| n.try_into().ok()) {
                Some(n) => s.screen_fx = Some(n),
                None => log::warn!("TH08_SCREEN_FX={v}: expected F:T,P0,P1,P2,P3; ignored"),
            }
        }
        s.shot = env_parse("TH08_SHOT");
        if let Some(v) = env("TH08_SHOT_SIZE") {
            let size = v.split_once('x').and_then(|(a, b)| {
                Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?))
            });
            if let Some(size) = size {
                s.shot_size = Some(size);
            } else {
                log::warn!("TH08_SHOT_SIZE={v}: expected WxH; ignored");
            }
        }
        s.turbo = env_parse("TH08_TURBO").unwrap_or(0);
        s.present_hz = env_parse("TH08_PRESENT_HZ");
        s.slot_test = env_parse("TH08_SLOT_TEST");
        s.anm = env("TH08_ANM");
        if let Some(v) = env("TH08_ANM_INT") {
            let pairs: Option<Vec<(u64, u16)>> = v
                .split(',')
                .map(|p| {
                    let (a, b) = p.trim().split_once(':')?;
                    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
                })
                .collect();
            match pairs {
                Some(p) => s.anm_int = p,
                None => log::warn!("TH08_ANM_INT={v}: expected F:ID,...; ignored"),
            }
        }
        if let Some(v) = env("TH08_ANM_POS") {
            let nums: Option<Vec<f32>> = v.split(',').map(|p| p.trim().parse().ok()).collect();
            match nums {
                Some(p) => s.anm_pos = p,
                None => log::warn!("TH08_ANM_POS={v}: expected X,Y[,DX]; ignored"),
            }
        }
        s.anm_mode = env_parse("TH08_ANM_MODE");
        s.se_log = env_bool("TH08_SE_LOG");
        s.drawlog = env("TH08_DRAWLOG");
        if let Some(v) = env("TH08_RESULT_SHOTS") {
            let nums: Option<Vec<u32>> = v.split(',').map(|p| p.trim().parse().ok()).collect();
            match nums {
                Some(p) => s.result_shots = p,
                None => log::warn!("TH08_RESULT_SHOTS={v}: expected N,...; ignored"),
            }
        }
        s.session_rng = env_parse("TH08_SESSION_RNG");
        if let Some(v) = env("TH08_SESSION_DUMP") {
            let pair = v.split_once('-').and_then(|(a, b)| {
                Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?))
            });
            if let Some(pair) = pair {
                s.session_dump = Some(pair);
            } else {
                log::warn!("TH08_SESSION_DUMP={v}: expected A-B; ignored");
            }
        }
        s.session_pb = env_bool("TH08_SESSION_PB");
        s.bdump = env_bool("TH08_BDUMP");
        s.idump = env_bool("TH08_IDUMP");
        s.edump = env_parse("TH08_EDUMP");
        s
    }

    // A normal game launch: saves (`th08.cfg`, `score.dat`, `replay/`) live in the game data directory, like
    // th06-rs and th07-rs.
    pub fn for_game(dir: PathBuf) -> Self {
        let mut s = Self::from_env();
        s.game_dir = Some(dir.clone());
        s.save_dir = Some(dir);
        s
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

    // Port save storage (`Ctx::host`): None for tools/tests that run without saves.
    pub fn storage(&self) -> crate::platform::Storage {
        crate::platform::Storage::new(self.save_dir.clone())
    }

    pub fn storage_dir(&self) -> Option<PathBuf> {
        self.save_dir.clone()
    }

    // The game window's host: keyboard, gamepads, the save storage.
    pub fn app_host(&self) -> Box<dyn crate::core::host::Host> {
        Box::new(crate::platform::AppHost::new(self.storage()))
    }

    // Audio output (`soundfont` and the platform's soundfont dirs).
    pub fn audio(&self) -> crate::audio::audio::AudioConfig {
        crate::audio::audio::AudioConfig {
            soundfont: self.soundfont.clone(),
            soundfont_dirs: self.soundfont_dirs.clone(),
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

    // Whether the game loads and writes `score.dat`, `th08.cfg` and replays.
    pub fn uses_saves(&self) -> bool {
        self.save_dir.is_some() && !self.is_tool_run()
    }

    // Development switches that disable score/replay writes so a debug run does not modify saves.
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
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

// Env switches for tools and tests (no save directory unless a test sets one).
pub fn get() -> &'static Settings {
    SETTINGS.get_or_init(Settings::from_env)
}

// Tests and tools: the game directory (TH08_DIR only).
pub fn test_game_dir() -> Option<PathBuf> {
    get().game_dir.clone()
}

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ending_and_mask_parsers() {
        assert_eq!(
            parse_ending("7c").unwrap(),
            Ending::Kind {
                shot: 7,
                kind: 'c'
            }
        );
        assert_eq!(
            parse_ending("end00a.end").unwrap(),
            Ending::File("end00a.end".into())
        );
        assert_eq!(parse_mask("0x8000"), Some(0x8000));
        assert_eq!(parse_mask("3"), Some(3));
        assert_eq!(parse_mask("nope"), None);
    }

    #[test]
    fn default_settings_are_hermetic() {
        let s = Settings::default();
        assert!(s.save_dir.is_none() && !s.uses_saves() && !s.is_tool_run());
        assert!(s.active_cheats().is_empty());
        assert_eq!(s.storage_dir(), None);
    }
}
