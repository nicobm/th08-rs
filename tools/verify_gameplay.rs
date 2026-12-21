//! End-to-end live Wayland/Vulkan verification for `th08` with real 東方永夜抄　～ Imperishable Night. assets.
//!
//! Runs the compiled game binary headlessly with scripted input and screenshots, checks that the title,
//! difficulty select, stage gameplay, pause menu and music room render, and exits non-zero on any failure.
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
}

struct Outputs {
    root: PathBuf,
    binary: PathBuf,
    assets: PathBuf,
}

impl Outputs {
    fn run(&self, case: &Case<'_>) -> Result<PathBuf, String> {
        let shot = Path::new("/tmp/th08_shot.png");
        let _ = std::fs::remove_file(shot);
        let mut cmd = Command::new(&self.binary);
        cmd.arg("--assets").arg(&self.assets);
        for (k, _) in std::env::vars_os() {
            if let Some(s) = k.to_str()
                && s.starts_with("TH08_")
            {
                cmd.env_remove(k);
            }
        }
        cmd.env("TH08_SHOT", case.shot_frame.to_string())
            .env("TH08_SHOT_SIZE", "640x480")
            .env("TH08_TURBO", "4")
            .env("TH08_INPUT", case.script)
            .env("TH08_NO_AUDIO", "1")
            .env("TH08_NO_GAMEPAD", "1");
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
        Ok(out)
    }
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

    // Title screen, then Enter to the difficulty select.
    let title = outputs.run(&Case {
        name: "title",
        script: "120:0",
        shot_frame: 120,
        extra_env: &[],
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

    println!("screenshots: {}", outputs.root.display());
    Ok(())
}
