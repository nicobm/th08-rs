//! Headless TH08 v1.00d Replay Parity Oracle.
//!
//! Plays real `.rpy` (`T8RP`) replay recordings through the live `th08-rs`
//! engine (`replay_runner`'s headless context, `Ctx::run_frame`) without any
//! window or GPU rasterizer, verifying 1:1 behavioral parity against the
//! recorded completion state:
//! - Every recorded stage is played in order to natural completion.
//! - Every completed stage ends with the exact recorded score (`StageRecord::score`).
//! - The final score matches the `.rpy` header score.
//! - No desync, early stop, or frame-limit timeout occurs.
//!
//! Usage:
//!   cargo run --release --bin replay-parity -- --assets <DIR> [--dir <REPLAYS_DIR>] [REPLAY.rpy ...]
//!   When no replay files or --dir are passed, defaults to tools/replays/.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::panic)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use th08::chain::task::Flow;
use th08::core::types::SceneId;
use th08::gamemanager::{F_RUNNING, Loading};
use th08::replay::{Replay, start_playback, validate_replay};

const MAX_FRAMES_PER_REPLAY: u64 = 400_000;

#[derive(Clone, Debug)]
struct ExpectedStage {
    stage_index: usize,
    expected_end_score: u32,
    expected_frames: usize,
}

#[derive(Clone, Debug)]
struct ReplayPlan {
    shot: u8,
    difficulty: u8,
    final_score: u32,
    stages: Vec<ExpectedStage>,
}

#[derive(Clone, Debug)]
struct ObservedStage {
    stage_index: usize,
    end_score: u32,
    frames: u64,
    lives: i32,
    bombs: i32,
    power: i32,
    graze: u32,
    spells: i32,
    clock: i32,
    rng_seed: u16,
    rng_total: u32,
}

fn plan_from_replay(path: &Path, replay: &Replay) -> Result<ReplayPlan, String> {
    let mut stages = Vec::new();
    for (stage_index, slot) in replay.stages.iter().enumerate() {
        let Some(record) = slot else {
            continue;
        };
        stages.push(ExpectedStage {
            stage_index,
            expected_end_score: record.score,
            // Stream layout: dummy word, one word per played frame, terminator, two fixed tail words.
            expected_frames: record.inputs.len().saturating_sub(4),
        });
    }
    if stages.is_empty() {
        return Err(format!("{}: replay contains 0 stages", path.display()));
    }
    Ok(ReplayPlan {
        shot: replay.shot(),
        difficulty: replay.difficulty(),
        final_score: replay.score(),
        stages,
    })
}

fn snapshot_stage(
    ctx: &th08::app::Ctx,
    stage_index: usize,
    end_score: u32,
    frames: u64,
) -> ObservedStage {
    let (lives, bombs, power, graze, spells, clock) = ctx.w.player.as_ref().map_or(
        (0, 0, 0, 0, 0, 0),
        |player| {
            let stats = &player.stats;
            (
                stats.lives as i32,
                stats.bombs as i32,
                stats.power as i32,
                stats.graze_total.max(0).cast_unsigned(),
                stats.spells,
                stats.clock,
            )
        },
    );
    ObservedStage {
        stage_index,
        end_score,
        frames,
        lives,
        bombs,
        power,
        graze,
        spells,
        clock,
        rng_seed: ctx.w.rng.state,
        rng_total: ctx.w.rng.total,
    }
}

fn run_single_replay(
    assets_dir: &Path,
    path: &Path,
) -> Result<(ReplayPlan, Vec<ObservedStage>), String> {
    let raw = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut ctx = th08::replay_runner::run::load(assets_dir.to_path_buf())
        .map_err(|e| format!("load assets {}: {e:#}", assets_dir.display()))?;
    let ver = ctx.w.game.ver_list.get().map(<[u8]>::to_vec);
    let replay = validate_replay(&raw, ver.as_deref())
        .map_err(|e| format!("{}: invalid replay: {e}", path.display()))?;
    let plan = plan_from_replay(path, &replay)?;

    ctx.set_emit(false);
    ctx.w.game.replay_ff = false;
    if !start_playback(&mut ctx.w.game, replay, None, None) {
        return Err(format!("{}: replay has no startable stage", path.display()));
    }

    let mut observed: Vec<ObservedStage> = Vec::new();
    let mut active_stage: Option<usize> = None;
    let mut stage_frames: u64 = 0;
    let mut last_score: u32 = 0;
    let mut entered_game = false;
    let mut finished_naturally = false;

    for _step in 0..MAX_FRAMES_PER_REPLAY {
        let flow = ctx.run_frame();
        if flow != Flow::Continue {
            return Err(format!(
                "{}: engine stopped ({flow:?}) after {} stage(s), last score {}",
                path.display(),
                observed.len(),
                last_score
            ));
        }
        let scene = ctx.w.game.scene;
        let requested = ctx.w.game.requested;
        let stage_index = ctx.w.game.stage % 9;
        let has_player = ctx.w.player.is_some();
        let running = ctx.w.game.flags & F_RUNNING != 0;
        let gameplay = running && ctx.w.game.loading_state() == Loading::Done;
        let score10 = ctx
            .w
            .player
            .as_ref()
            .map_or(0, |player| {
                u32::try_from(player.stats.score10.max(0)).unwrap_or(u32::MAX)
            });

        if scene == SceneId::Game && has_player {
            entered_game = true;
            if active_stage.is_none() {
                active_stage = Some(stage_index);
                stage_frames = 0;
            }
            if gameplay {
                stage_frames += 1;
            }
            last_score = score10;

            if requested == SceneId::ReplayEnd {
                if let Some(prev) = active_stage.take() {
                    observed.push(snapshot_stage(&ctx, prev, last_score, stage_frames));
                }
                finished_naturally = true;
                break;
            }
            if requested == SceneId::NextStage {
                if let Some(prev) = active_stage.take() {
                    observed.push(snapshot_stage(&ctx, prev, last_score, stage_frames));
                }
                stage_frames = 0;
            }
        } else if entered_game && matches!(scene, SceneId::Menu | SceneId::Result | SceneId::Ending)
        {
            if let Some(prev) = active_stage.take() {
                observed.push(snapshot_stage(&ctx, prev, last_score, stage_frames));
            }
            finished_naturally = true;
            break;
        }
    }

    if !finished_naturally {
        return Err(format!(
            "{}: did not finish naturally within {MAX_FRAMES_PER_REPLAY} frames (stages observed: {}, last score: {})",
            path.display(),
            observed.len(),
            last_score
        ));
    }

    Ok((plan, observed))
}

fn verify_plan(plan: &ReplayPlan, observed: &[ObservedStage]) -> Result<(), String> {
    if observed.len() != plan.stages.len() {
        return Err(format!(
            "stage count mismatch: expected {} stages, played {} (last observed: {:?})",
            plan.stages.len(),
            observed.len(),
            observed.last()
        ));
    }
    for (expected, got) in plan.stages.iter().zip(observed.iter()) {
        if got.stage_index != expected.stage_index {
            return Err(format!(
                "stage order mismatch: expected stage index {}, got {}",
                expected.stage_index, got.stage_index
            ));
        }
        if got.end_score != expected.expected_end_score {
            return Err(format!(
                "stage {} DESYNC: expected end score10 {}, got {} (diff {:?}), frames={} (rec {}), lives={}, bombs={}, power={}, graze={}, spells={}, clock={}, rng=0x{:04x}#{}",
                expected.stage_index + 1,
                expected.expected_end_score,
                got.end_score,
                i64::from(got.end_score) - i64::from(expected.expected_end_score),
                got.frames,
                expected.expected_frames,
                got.lives,
                got.bombs,
                got.power,
                got.graze,
                got.spells,
                got.clock,
                got.rng_seed,
                got.rng_total,
            ));
        }
    }
    if let Some(last) = observed.last()
        && last.end_score != plan.final_score
    {
        return Err(format!(
            "final score mismatch: expected score10 {}, got {}",
            plan.final_score, last.end_score
        ));
    }
    Ok(())
}

fn collect_replays(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rpy"))
        {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

fn main() -> ExitCode {
    let mut assets_dir: Option<PathBuf> = None;
    let mut replays: Vec<PathBuf> = Vec::new();

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--assets" => {
                let Some(value) = args.next() else {
                    eprintln!("error: --assets requires a directory");
                    return ExitCode::from(2);
                };
                assets_dir = Some(PathBuf::from(value));
            }
            "--dir" => {
                let Some(value) = args.next() else {
                    eprintln!("error: --dir requires a directory");
                    return ExitCode::from(2);
                };
                match collect_replays(Path::new(&value)) {
                    Ok(mut list) => replays.append(&mut list),
                    Err(error) => {
                        eprintln!("error: {error}");
                        return ExitCode::from(2);
                    }
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: replay-parity --assets <ASSETS_DIR> [--dir <REPLAY_DIR>] [REPLAY.rpy ...]\n\
                     When no replay files or --dir are passed, defaults to tools/replays/."
                );
                return ExitCode::SUCCESS;
            }
            other => replays.push(PathBuf::from(other)),
        }
    }

    let Some(assets_dir) = assets_dir else {
        eprintln!("error: --assets <DIR> is required");
        return ExitCode::from(2);
    };
    if !th08::sources::find_file(&assets_dir, "th08.dat").is_file() {
        eprintln!(
            "error: {} does not contain th08.dat",
            assets_dir.display()
        );
        return ExitCode::from(2);
    }
    if replays.is_empty() {
        let default_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/replays");
        if default_dir.is_dir() {
            match collect_replays(&default_dir) {
                Ok(mut list) => replays.append(&mut list),
                Err(error) => {
                    eprintln!("error: {error}");
                    return ExitCode::from(2);
                }
            }
        }
    }
    if replays.is_empty() {
        eprintln!("error: pass at least one .rpy file or --dir <REPLAY_DIR>");
        return ExitCode::from(2);
    }

    let mut passed = 0usize;
    let total = replays.len();

    for path in &replays {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        match run_single_replay(&assets_dir, path) {
            Ok((plan, observed)) => match verify_plan(&plan, &observed) {
                Ok(()) => {
                    passed += 1;
                    println!(
                        "[PASS] {name}: shot {} difficulty {}, {} stage(s), exact score {} (frames {})",
                        plan.shot,
                        plan.difficulty,
                        observed.len(),
                        u64::from(plan.final_score) * 10,
                        observed
                            .iter()
                            .zip(plan.stages.iter())
                            .map(|(stage, expected)| format!(
                                "{}/{}",
                                stage.frames, expected.expected_frames
                            ))
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                }
                Err(error) => {
                    eprintln!("[FAIL] {name}: {error}");
                    for got in &observed {
                        eprintln!(
                            "       Stage {}: score10={} (score {}), frames={}, lives={}, bombs={}, power={}, graze={}, spells={}, clock={}, rng=0x{:04x}#{}",
                            got.stage_index + 1,
                            got.end_score,
                            u64::from(got.end_score) * 10,
                            got.frames,
                            got.lives,
                            got.bombs,
                            got.power,
                            got.graze,
                            got.spells,
                            got.clock,
                            got.rng_seed,
                            got.rng_total,
                        );
                    }
                }
            },
            Err(error) => eprintln!("[FAIL] {name}: {error}"),
        }
    }

    println!("Replay parity summary: {passed} / {total} passed");
    if passed == total {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
