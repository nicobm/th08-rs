//! End-to-end live Wayland/Vulkan verification for `th08` with real 東方永夜抄　～ Imperishable Night. assets.
//!
//! Runs the compiled game binary with a hidden Wayland window (`TH08_HEADLESS=1`), fast logical frames
//! (`TH08_FAST_FRAMES=1`), scripted input and offscreen frame captures, checks title/menu screens, stage starts,
//! pause, music room, options/key config, practice, replay playback, endings and live audio, plus sandboxed
//! live name-entry/replay-save flows, Last Word and all shot/difficulty combinations, and exits non-zero on any
//! failure.
//!
//! Usage:
//!     cargo build --bin th08
//!     cargo run --example verify_gameplay -- /path/to/TH08_assets_folder

use image::GenericImageView;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_assets_dir() -> Option<PathBuf> {
    for key in ["TH08_ASSETS_DIR", "TH08_DIR"] {
        if let Ok(v) = std::env::var(key)
            && !v.is_empty()
        {
            return Some(PathBuf::from(v));
        }
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let installed = base.join("th08-rs");
    installed.is_dir().then_some(installed)
}

fn image_stats(rgb: &[u8]) -> (f64, usize) {
    let n = rgb.len() / 3;
    let mut non_black = 0usize;
    let mut colors = HashSet::new();
    for px in rgb.as_chunks::<3>().0 {
        if px[0] > 8 || px[1] > 8 || px[2] > 8 {
            non_black += 1;
        }
        if colors.len() < 4096 {
            colors.insert((u32::from(px[0] >> 3) << 10) | (u32::from(px[1] >> 3) << 5) | u32::from(px[2] >> 3));
        }
    }
    (100.0 * non_black as f64 / n.max(1) as f64, colors.len())
}

fn diff_pct(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let n = a.len() / 3;
    let changed = a
        .as_chunks::<3>()
        .0
        .iter()
        .zip(b.as_chunks::<3>().0)
        .filter(|(p, q)| {
            u16::from(p[0].abs_diff(q[0])) + u16::from(p[1].abs_diff(q[1])) + u16::from(p[2].abs_diff(q[2])) > 15
        })
        .count();
    100.0 * changed as f64 / n.max(1) as f64
}

fn decode_rgb(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let img = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (w, h) = img.dimensions();
    Ok((w, h, img.to_rgb8().into_raw()))
}

struct Case<'a> {
    name: &'a str,
    script: &'a str,
    shot_frame: u32,
    extra_env: &'a [(&'a str, &'a str)],
    // Keep the audio device enabled so live BGM/SE checks can inspect audio logs.
    audio: bool,
}

struct Outputs {
    root: PathBuf,
    binary: PathBuf,
    assets: PathBuf,
}

impl Outputs {
    fn run_with_log(&self, case: &Case<'_>) -> Result<(PathBuf, String), String> {
        self.run_at_with_log(&self.assets, case)
    }

    fn run(&self, case: &Case<'_>) -> Result<PathBuf, String> {
        self.run_with_log(case).map(|(path, _)| path)
    }

    fn run_at(&self, assets: &Path, case: &Case<'_>) -> Result<PathBuf, String> {
        self.run_at_with_log(assets, case).map(|(path, _)| path)
    }

    fn run_at_with_log(
        &self,
        assets: &Path,
        case: &Case<'_>,
    ) -> Result<(PathBuf, String), String> {
        let shot = Path::new("/tmp/th08_shot.png");
        let _ = std::fs::remove_file(shot);
        let mut cmd = Command::new(&self.binary);
        cmd.arg("--assets").arg(assets);
        for (k, _) in std::env::vars_os() {
            if let Some(s) = k.to_str()
                && s.starts_with("TH08_")
            {
                cmd.env_remove(k);
            }
        }
        cmd.env("TH08_HEADLESS", "1")
            .env("TH08_FAST_FRAMES", "1")
            .env("TH08_SHOT", case.shot_frame.to_string())
            .env("TH08_SHOT_SIZE", "640x480")
            .env("TH08_INPUT", case.script)
            .env("TH08_NO_GAMEPAD", "1");
        if case.audio {
            cmd.env_remove("TH08_NO_AUDIO");
        } else {
            cmd.env("TH08_NO_AUDIO", "1");
        }
        for (k, v) in case.extra_env {
            cmd.env(k, v);
        }
        let Output {
            status,
            stdout,
            stderr,
        } = cmd
            .output()
            .map_err(|e| format!("{}: {e}", case.name))?;
        if !status.success() {
            return Err(format!(
                "{}: exit {}: {} {}",
                case.name,
                status.code().unwrap_or(-1),
                String::from_utf8_lossy(&stderr),
                String::from_utf8_lossy(&stdout)
            ));
        }
        let combined = format!("{}\n{}", String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&stderr));
        if combined.to_ascii_lowercase().contains("panic") {
            return Err(format!("{}: game panicked: {combined}", case.name));
        }
        if !shot.is_file() {
            return Err(format!("{}: screenshot was not written", case.name));
        }
        let out = self.root.join(format!("{}.png", case.name));
        std::fs::copy(shot, &out).map_err(|e| format!("{}: copy screenshot: {e}", case.name))?;
        let _ = std::fs::remove_file(shot);
        Ok((out, combined))
    }

    // Temporary save sandbox for verification cases that exercise score.dat, th08.cfg or replay writes:
    // hardlink the real game archives (symlink fallback across filesystems) so the user's asset folder stays
    // untouched.
    fn sandbox(&self, name: &str) -> Result<PathBuf, String> {
        let dir = self.root.join(format!("sandbox_{name}"));
        if dir.exists() {
            std::fs::remove_dir_all(&dir)
                .map_err(|e| format!("sandbox_{name}: clean: {e}"))?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("sandbox_{name}: create: {e}"))?;
        for file in ["th08.dat", "thbgm.dat"] {
            let src = self.assets.join(file);
            let dst = dir.join(file);
            if !src.is_file() {
                return Err(format!("sandbox_{name}: missing {}", src.display()));
            }
            if std::fs::hard_link(&src, &dst).is_err() {
                std::os::unix::fs::symlink(&src, &dst)
                    .map_err(|e| format!("sandbox_{name}: link {file}: {e}"))?;
            }
        }
        Ok(dir)
    }
}

struct Script {
    text: String,
    frames: u32,
}

impl Script {
    fn new() -> Self {
        Self {
            text: String::new(),
            frames: 0,
        }
    }

    fn hold(&mut self, frames: u32, mask: u16) {
        use std::fmt::Write as _;
        if !self.text.is_empty() {
            self.text.push(',');
        }
        let _ = write!(self.text, "{frames}:{mask:#x}");
        self.frames += frames;
    }

    fn frames(&self) -> u32 {
        self.frames
    }
}

fn check_screen(
    name: &str,
    rgb: &[u8],
    ref_rgb: &[u8],
    min_nonblack: f64,
    min_colors: usize,
    min_diff: f64,
) -> Result<(), String> {
    let (nonblack, colors) = image_stats(rgb);
    let diff = diff_pct(ref_rgb, rgb);
    println!("[{name}] non_black={nonblack:.1}% colors={colors} diff_vs_ref={diff:.1}%");
    if nonblack < min_nonblack || colors < min_colors || diff < min_diff {
        return Err(format!("{name}: screen check failed"));
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => {
            println!("ALL GAMEPLAY CHECKS PASSED");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("verify_gameplay: {e}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), String> {
    let bin = repo_root().join("target/debug/th08");
    if !bin.is_file() {
        return Err(format!(
            "missing {}; run `cargo build --bin th08` first",
            bin.display()
        ));
    }
    let assets = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(default_assets_dir)
        .ok_or_else(|| {
            "usage: cargo run --example verify_gameplay -- /path/to/TH08_assets_folder".to_owned()
        })?;
    let assets = assets
        .canonicalize()
        .map_err(|e| format!("{}: {e}", assets.display()))?;
    if !assets.is_dir() {
        return Err(format!("{} is not a directory", assets.display()));
    }
    let root = std::env::temp_dir().join(format!("th08-verify-gameplay-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let outputs = Outputs { root, binary: bin, assets };
    println!("assets: {}", outputs.assets.display());

    let title = outputs.run(&Case {
        name: "title",
        script: "120:0",
        shot_frame: 120,
        extra_env: &[],
        audio: false,
    })?;
    let (w, h, title_rgb) = decode_rgb(&title)?;
    if (w, h) != (640, 480) {
        return Err(format!("title: expected 640x480, got {w}x{h}"));
    }
    let (title_nonblack, title_colors) = image_stats(&title_rgb);
    println!("[title] non_black={title_nonblack:.1}% colors={title_colors}");
    if title_nonblack < 15.0 || title_colors < 100 {
        return Err(format!(
            "title looks blank: non_black={title_nonblack:.1}% colors={title_colors}"
        ));
    }

    let difficulty = outputs.run(&Case {
        name: "difficulty",
        script: "130:0,1:0x1000,29:0",
        shot_frame: 160,
        extra_env: &[],
        audio: false,
    })?;
    let (_, _, difficulty_rgb) = decode_rgb(&difficulty)?;
    let (diff_nonblack, diff_colors) = image_stats(&difficulty_rgb);
    let diff_title = diff_pct(&title_rgb, &difficulty_rgb);
    println!(
        "[difficulty] non_black={diff_nonblack:.1}% colors={diff_colors} diff_vs_title={diff_title:.1}%"
    );
    if diff_nonblack < 15.0 || diff_colors < 100 || diff_title < 10.0 {
        return Err("difficulty screen did not replace the title".to_owned());
    }

    // Full menu path into stage 1, holding shot once gameplay starts.
    let stage = outputs.run(&Case {
        name: "stage1_menu",
        script: "130:0,1:0x1000,29:0,1:0x1000,49:0,1:0x1000,300:0,390:1",
        shot_frame: 900,
        extra_env: &[],
        audio: false,
    })?;
    let (_, _, stage_rgb) = decode_rgb(&stage)?;
    let (stage_nonblack, stage_colors) = image_stats(&stage_rgb);
    let stage_diff = diff_pct(&title_rgb, &stage_rgb);
    println!(
        "[stage1_menu] non_black={stage_nonblack:.1}% colors={stage_colors} diff_vs_title={stage_diff:.1}%"
    );
    if stage_nonblack < 20.0 || stage_colors < 100 || stage_diff < 20.0 {
        return Err("stage 1 did not leave the title/menu".to_owned());
    }

    // Direct stage start with scripted shooting, focus and a bomb.
    let battle = outputs.run(&Case {
        name: "stage1_direct",
        script: "500:1,40:5,1:2,159:1",
        shot_frame: 700,
        extra_env: &[("TH08_STAGE", "1"), ("TH08_INVULN", "1")],
        audio: false,
    })?;
    let (_, _, battle_rgb) = decode_rgb(&battle)?;
    let (battle_nonblack, battle_colors) = image_stats(&battle_rgb);
    let battle_diff = diff_pct(&stage_rgb, &battle_rgb);
    println!(
        "[stage1_direct] non_black={battle_nonblack:.1}% colors={battle_colors} diff_vs_menu_stage={battle_diff:.1}%"
    );
    if battle_nonblack < 20.0 || battle_colors < 100 || battle_diff < 5.0 {
        return Err("direct stage 1 capture looks wrong".to_owned());
    }

    // Pause menu over the direct stage.
    let paused = outputs.run(&Case {
        name: "paused",
        script: "500:1,40:5,1:2,109:1,1:8,49:0",
        shot_frame: 700,
        extra_env: &[("TH08_STAGE", "1"), ("TH08_INVULN", "1")],
        audio: false,
    })?;
    let (_, _, paused_rgb) = decode_rgb(&paused)?;
    let (paused_nonblack, paused_colors) = image_stats(&paused_rgb);
    let pause_diff = diff_pct(&battle_rgb, &paused_rgb);
    println!(
        "[paused] non_black={paused_nonblack:.1}% colors={paused_colors} diff_vs_battle={pause_diff:.1}%"
    );
    if paused_nonblack < 20.0 || paused_colors < 100 || pause_diff < 1.0 {
        return Err("pause menu did not visibly change the frame".to_owned());
    }

    // Music room from the title menu: four Down presses skip locked Extra / Spell Practice items.
    let music = outputs.run(&Case {
        name: "music_room",
        script: "130:0,2:0x20,18:0,2:0x20,18:0,2:0x20,18:0,2:0x20,18:0,2:1,18:0,300:0",
        shot_frame: 600,
        extra_env: &[],
        audio: false,
    })?;
    let (_, _, music_rgb) = decode_rgb(&music)?;
    let (music_nonblack, music_colors) = image_stats(&music_rgb);
    let music_diff = diff_pct(&title_rgb, &music_rgb);
    println!(
        "[music_room] non_black={music_nonblack:.1}% colors={music_colors} diff_vs_title={music_diff:.1}%"
    );
    if music_nonblack < 15.0 || music_colors < 100 || music_diff < 15.0 {
        return Err("music room did not render".to_owned());
    }

    check_menus(&outputs, &title_rgb)?;
    check_stages(&outputs, &title_rgb)?;
    check_audio(&outputs, &title_rgb)?;
    check_extra_scenarios(&outputs, &title_rgb)?;

    println!("screenshots: {}", outputs.root.display());
    Ok(())
}

fn check_menus(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    // Option menu and key config via the title menu (Up wraps to Quit then Option).
    let options = outputs.run(&Case {
        name: "options_menu",
        script: "130:0,3:0x10,20:0,3:0x10,20:0,3:0x1,60:0",
        shot_frame: 300,
        extra_env: &[],
        audio: false,
    })?;
    let (_, _, options_rgb) = decode_rgb(&options)?;
    check_screen("options_menu", &options_rgb, title_rgb, 15.0, 100, 2.0)?;

    let key_config = outputs.run(&Case {
        name: "key_config",
        script: "130:0,3:0x10,20:0,3:0x10,20:0,3:0x1,80:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x1,80:0",
        shot_frame: 500,
        extra_env: &[],
        audio: false,
    })?;
    let (_, _, key_config_rgb) = decode_rgb(&key_config)?;
    check_screen("key_config", &key_config_rgb, &options_rgb, 15.0, 100, 1.0)?;

    // Practice Start with TH08_UNLOCK for deterministic menu entries; fourth Shot enters the practice stage.
    let practice = outputs.run(&Case {
        name: "stage_practice",
        script: "130:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x1,60:0,3:0x1,60:0,3:0x1,60:0,3:0x1,120:0",
        shot_frame: 700,
        extra_env: &[("TH08_UNLOCK", "1")],
        audio: false,
    })?;
    let (_, _, practice_rgb) = decode_rgb(&practice)?;
    check_screen("stage_practice", &practice_rgb, title_rgb, 20.0, 100, 15.0)?;

    // Spell Practice menu: stage select then card list (TH08_UNLOCK unlocks menu entries).
    let spell_menu = outputs.run(&Case {
        name: "spell_practice_menu",
        script: "130:0,3:0x20,12:0,3:0x20,12:0,3:0x1,80:0,3:0x1,80:0",
        shot_frame: 380,
        extra_env: &[("TH08_UNLOCK", "1")],
        audio: false,
    })?;
    let (_, _, spell_rgb) = decode_rgb(&spell_menu)?;
    check_screen("spell_practice_menu", &spell_rgb, title_rgb, 15.0, 100, 5.0)?;

    // Result viewer: Down x3 from Start skips locked Extra/Spell Practice and reaches Result.
    let result_viewer = outputs.run(&Case {
        name: "result_viewer",
        script: "130:0,3:0x20,12:0,3:0x20,12:0,3:0x20,12:0,3:0x1,80:0",
        shot_frame: 320,
        extra_env: &[],
        audio: false,
    })?;
    let (_, _, result_rgb) = decode_rgb(&result_viewer)?;
    check_screen("result_viewer", &result_rgb, title_rgb, 15.0, 100, 5.0)?;

    // Replay playback from the archive's own attract replay.
    let replay = outputs.run(&Case {
        name: "replay_playback",
        script: "400:0",
        shot_frame: 400,
        extra_env: &[("TH08_REPLAY", "demo0")],
        audio: false,
    })?;
    let (_, _, replay_rgb) = decode_rgb(&replay)?;
    check_screen("replay_playback", &replay_rgb, title_rgb, 20.0, 100, 10.0)?;

    // Good ending script (0b) via debug ending start.
    let ending = outputs.run(&Case {
        name: "ending_playback",
        script: "300:0",
        shot_frame: 300,
        extra_env: &[("TH08_ENDING", "0b")],
        audio: false,
    })?;
    let (_, _, ending_rgb) = decode_rgb(&ending)?;
    check_screen("ending_playback", &ending_rgb, title_rgb, 15.0, 100, 10.0)?;

    // Staff roll directly from its .end script (long fade-in, so use a higher logic/draw ratio).
    let staff = outputs.run(&Case {
        name: "staff_roll",
        script: "3000:0",
        shot_frame: 3000,
        extra_env: &[("TH08_ENDING", "staff00b.end")],
        audio: false,
    })?;
    let (_, _, staff_rgb) = decode_rgb(&staff)?;
    check_screen("staff_roll", &staff_rgb, title_rgb, 15.0, 100, 10.0)?;
    Ok(())
}

fn check_stages(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    // Fast-forward stage 1 to its boss spell-card phase (Wriggle Nightbug, active card + bonus UI).
    let boss = outputs.run(&Case {
        name: "stage1_boss_spellcard",
        script: "500:0",
        shot_frame: 500,
        extra_env: &[
            ("TH08_STAGE", "1"),
            ("TH08_STAGE_FRAME", "3600"),
            ("TH08_INVULN", "1"),
        ],
        audio: false,
    })?;
    let (_, _, boss_rgb) = decode_rgb(&boss)?;
    check_screen("stage1_boss_spellcard", &boss_rgb, title_rgb, 20.0, 100, 15.0)?;

    for (name, stage) in [
        ("stage_2", "2"),
        ("stage_3", "3"),
        ("stage_4a", "4a"),
        ("stage_4b", "4b"),
        ("stage_5", "5"),
        ("stage_6a", "6a"),
        ("stage_6b", "6b"),
        ("extra_stage", "8"),
    ] {
        let env = [("TH08_STAGE", stage), ("TH08_INVULN", "1")];
        let shot = outputs.run(&Case {
            name,
            script: "500:0",
            shot_frame: 500,
            extra_env: &env,
            audio: false,
        })?;
        let (_, _, rgb) = decode_rgb(&shot)?;
        check_screen(name, &rgb, title_rgb, 20.0, 100, 15.0)?;
    }
    Ok(())
}

fn check_extra_scenarios(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    check_name_entry(outputs, title_rgb)?;
    check_replay_flow(outputs, title_rgb)?;
    check_last_word(outputs, title_rgb)?;
    check_shot_matrix(outputs, title_rgb)?;
    Ok(())
}

fn check_name_entry(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    // Stage 1 Easy with scripted shooting: after three deaths the continue menu opens; confirm the default
    // "No", enter the result name screen (cursor starts on END after the boot save), move to A, type
    // "ABCDEFGH", confirm END, dismiss the end panel, decline replay saving and return to the menu.
    let mut script = Script::new();
    script.hold(2200, 1);
    script.hold(255, 0);
    script.hold(3, 1);
    script.hold(600, 0);
    script.hold(3, 0x20);
    script.hold(5, 0);
    script.hold(3, 0x80);
    script.hold(5, 0);
    script.hold(3, 1);
    script.hold(5, 0);
    for _ in 0..7 {
        script.hold(3, 0x80);
        script.hold(5, 0);
        script.hold(3, 1);
        script.hold(5, 0);
    }
    script.hold(60, 0);
    let typing_frame = script.frames() - 30;
    script.hold(3, 1);
    script.hold(5, 0);
    script.hold(120, 0);
    script.hold(3, 1);
    script.hold(5, 0);
    script.hold(45, 0);
    script.hold(3, 0x2);
    script.hold(5, 0);
    script.hold(400, 0);

    let typing_sandbox = outputs.sandbox("name_entry_typing")?;
    let typing = outputs.run_at(
        &typing_sandbox,
        &Case {
            name: "name_entry_typing",
            script: &script.text,
            shot_frame: typing_frame,
            extra_env: &[("TH08_STAGE", "1"), ("TH08_RANK", "0"), ("TH08_SEED", "1")],
            audio: false,
        },
    )?;
    let (_, _, typing_rgb) = decode_rgb(&typing)?;
    check_screen("name_entry_typing", &typing_rgb, title_rgb, 15.0, 100, 10.0)?;

    let sandbox = outputs.sandbox("name_entry")?;
    let full = outputs.run_at(
        &sandbox,
        &Case {
            name: "name_entry_live_flow",
            script: &script.text,
            shot_frame: script.frames(),
            extra_env: &[
                ("TH08_STAGE", "1"),
                ("TH08_RANK", "0"),
                ("TH08_SEED", "1"),
                ("TH08_PERSIST", "1"),
            ],
            audio: false,
        },
    )?;
    let (_, _, full_rgb) = decode_rgb(&full)?;
    check_screen("name_entry_live_flow", &full_rgb, title_rgb, 15.0, 100, 0.0)?;
    let bytes = std::fs::read(sandbox.join("score.dat"))
        .map_err(|e| format!("name_entry_live_flow: read score.dat: {e}"))?;
    let scores = th08::formats::scoredat::ScoreDat::parse(&bytes, None)
        .map_err(|e| format!("name_entry_live_flow: parse score.dat: {e}"))?;
    let Some(entry) = scores.hscr.iter().find(|h| h.name() == "ABCDEFGH") else {
        return Err("name_entry_live_flow: named high-score entry missing from score.dat".to_owned());
    };
    if entry.shot() != 0 || entry.difficulty() != 0 || entry.score() <= 10_000 {
        return Err(format!(
            "name_entry_live_flow: unexpected entry shot={} difficulty={} score={}",
            entry.shot(),
            entry.difficulty(),
            entry.score()
        ));
    }
    if scores.lsnm[..8] != b"ABCDEFGH"[..] {
        return Err(format!(
            "name_entry_live_flow: LSNM is {:?}",
            &scores.lsnm[..8]
        ));
    }
    println!(
        "[name_entry_live_flow] saved score={} name={}",
        entry.score(),
        entry.name()
    );
    Ok(())
}

fn check_replay_flow(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    let sandbox = outputs.sandbox("replay")?;
    let shot = outputs.run_at(
        &sandbox,
        &Case {
            name: "replay_record_and_save",
            script: "600:1",
            shot_frame: 600,
            extra_env: &[
                ("TH08_STAGE", "1"),
                ("TH08_RANK", "0"),
                ("TH08_SEED", "1"),
                ("TH08_PERSIST", "1"),
                ("TH08_REPLAY_SAVE", "1"),
            ],
            audio: false,
        },
    )?;
    let (_, _, shot_rgb) = decode_rgb(&shot)?;
    check_screen("replay_record_and_save", &shot_rgb, title_rgb, 20.0, 100, 15.0)?;
    let path = sandbox.join("replay/th8_01.rpy");
    let bytes = std::fs::read(&path)
        .map_err(|e| format!("replay_record_and_save: read {}: {e}", path.display()))?;
    let replay = th08::formats::replay::Replay::parse(&bytes, None)
        .map_err(|e| format!("replay_record_and_save: parse replay: {e}"))?;
    let Some(record) = replay.stages[0].as_ref() else {
        return Err("replay_record_and_save: stage 1 record missing".to_owned());
    };
    if replay.shot() != 0 || replay.difficulty() != 0 || record.inputs.len() <= 100 {
        return Err(format!(
            "replay_record_and_save: unexpected replay shot={} difficulty={} inputs={}",
            replay.shot(),
            replay.difficulty(),
            record.inputs.len()
        ));
    }

    // From the title menu: Down x2 skips locked Extra/Spell Practice and reaches Replay item 4; enter the replay
    // list, confirm the recorded file, its stage and playback speed; playback starts stage 1.
    let menu_script =
        "130:0,3:0x20,12:0,3:0x20,12:0,3:0x1,80:0,3:0x1,40:0,3:0x1,40:0,3:0x1,300:0";
    let (menu_shot, log) = outputs.run_at_with_log(
        &sandbox,
        &Case {
            name: "replay_menu_playback",
            script: menu_script,
            shot_frame: 720,
            extra_env: &[("TH08_PERSIST", "1"), ("RUST_LOG", "info")],
            audio: false,
        },
    )?;
    let (_, _, menu_rgb) = decode_rgb(&menu_shot)?;
    check_screen("replay_menu_playback", &menu_rgb, title_rgb, 20.0, 100, 10.0)?;
    if !log.contains("scene 1 -> 2") || !log.contains("stage 0 start") {
        return Err(format!(
            "replay_menu_playback: replay did not start playback: {log}"
        ));
    }
    println!(
        "[replay_record_and_save] replay bytes={} inputs={} menu_playback=ok",
        bytes.len(),
        record.inputs.len()
    );
    Ok(())
}

fn check_last_word(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    // TH08_UNLOCK unlocks the menu; the clear mask makes LastWord_ComputeUnlocks set FLSP[10] = card 215,
    // then Spell Practice -> Last Word row -> card 215 starts its live stage.
    let mut script = String::from(
        "130:0,3:0x20,12:0,3:0x20,12:0,3:0x1,80:0,3:0x10,20:0,3:0x1,80:0",
    );
    for _ in 0..10 {
        script.push_str(",3:0x20,4:0");
    }
    script.push_str(",3:0x1,700:0");
    let (shot, log) = outputs.run_with_log(&Case {
        name: "last_word_live_flow",
        script: &script,
        shot_frame: 1000,
        extra_env: &[
            ("TH08_UNLOCK", "1"),
            ("TH08_CLRD", "4,0,0x4000"),
            ("TH08_INVULN", "1"),
            ("TH08_SEED", "1"),
            ("RUST_LOG", "info"),
        ],
        audio: false,
    })?;
    let (_, _, rgb) = decode_rgb(&shot)?;
    check_screen("last_word_live_flow", &rgb, title_rgb, 20.0, 100, 15.0)?;
    if !log.contains("spell card 215") {
        return Err(format!(
            "last_word_live_flow: Last Word card 215 did not start: {log}"
        ));
    }
    println!("[last_word_live_flow] spell card 215 started");
    Ok(())
}

fn check_shot_matrix(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    // Every shot type 0–11 on Easy..Lunatic (stage 1) and Extra (stage EX), live through the real binary.
    for shot in 0..12u8 {
        for rank in 0..=4i32 {
            let player = shot.to_string();
            let rank_s = rank.to_string();
            let stage = if rank == 4 { "8" } else { "1" };
            let name = if shot == 0 && rank == 0 {
                "all_shot_types_and_difficulties".to_owned()
            } else {
                format!("shot_type_{shot}_difficulty_{rank}")
            };
            let script = "160:1".to_owned();
            let env = [
                ("TH08_STAGE", stage),
                ("TH08_RANK", rank_s.as_str()),
                ("TH08_PLAYER", player.as_str()),
                ("TH08_SEED", "1"),
                ("TH08_INVULN", "1"),
            ];
            let path = outputs.run(&Case {
                name: &name,
                script: &script,
                shot_frame: 160,
                extra_env: &env,
                audio: false,
            })?;
            let (_, _, rgb) = decode_rgb(&path)?;
            check_screen(&name, &rgb, title_rgb, 20.0, 100, 15.0)?;
        }
    }
    println!("[all_shot_types_and_difficulties] 12 shots x 5 difficulties passed");
    Ok(())
}

fn check_audio(outputs: &Outputs, title_rgb: &[u8]) -> Result<(), String> {
    // Live audio: keep the PulseAudio/PipeWire backend enabled and assert BGM + SE logs.
    let (audio_shot, audio_log) = outputs.run_with_log(&Case {
        name: "live_audio_bgm_and_sfx",
        script: "500:1",
        shot_frame: 700,
        extra_env: &[
            ("TH08_STAGE", "1"),
            ("TH08_INVULN", "1"),
            ("TH08_SE_LOG", "1"),
            ("RUST_LOG", "info"),
        ],
        audio: true,
    })?;
    let (_, _, audio_rgb) = decode_rgb(&audio_shot)?;
    check_screen("live_audio_bgm_and_sfx", &audio_rgb, title_rgb, 20.0, 100, 15.0)?;
    let has_output = audio_log.contains("audio: oxisound-pulse");
    let has_bgm = audio_log.contains("bgm th08_") && audio_log.contains("playing");
    let has_se = audio_log.contains(" se [(");
    println!("[live_audio_bgm_and_sfx] output={has_output} bgm={has_bgm} se={has_se}");
    if !has_output || !has_bgm || !has_se {
        return Err("live audio did not report output, BGM playback and SE activity".to_owned());
    }
    Ok(())
}
