#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Replays (15 §3, 11 §6): playback and recording; the .rpy codec is `crate::replay`.

use crate::gamemanager::GameFlags;
use crate::core::types::{Difficulty, lo8};
use anyhow::{Result, bail};



fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    let Some(s) = b.get(o..o + 4) else {
        return 0;
    };
    let Ok(bytes) = <[u8; 4]>::try_from(s) else {
        return 0;
    };
    u32::from_le_bytes(bytes)
}

fn put_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

// ValidateReplay (15 §3.7) with the boot-loaded version list (`HostIo::ver_list`).
pub fn validate_replay(file: &[u8], ver: Option<&[u8]>) -> std::result::Result<Replay, ReplayError> {
    Replay::validate_replay(file, ver)
}

// ReplayManager::PlayOnUpdate 0x452550 prio 6, ReplayManager::RecordOnUpdate2 0x4522A0 prio 7, ReplayManager::RecordOnUpdate 0x452310 prio 17,
// ReplayManager::PlayOnUpdate2 0x452490 prio 18 (15 §3.1, 11 §1.4).
pub const PLAY_PRIO: u16 = 6;
pub const HOOK_PRIO: u16 = 7;
pub const RECORD_PRIO: u16 = 17;
pub const FF_PRIO: u16 = 18;

// Calc tags of the replay task's nodes.
const TAG_MAIN: u8 = 0;
const TAG_FF: u8 = 1;
const TAG_HOOK: u8 = 2;

// Runtime replay object (15 §3.1): mode 0 records, mode 1 plays back. The data lives in `Game::rpy`; owned by
// `GameManager.replay`, its chain nodes are `ReplayTask`.
#[derive(Clone)]
pub struct ReplayManager {
    play: bool,
    stage: usize,
    // +0x50 input cursor (in words), +0 frame counter, +4 clear-bonus frame counter, fps cursor q (+0xA0).
    cursor: usize,
    frame: u32,
    bonus_frames: u32,
    fps_q: usize,
    // Playback's key-repeat emulation counter (0x164D53C).
    repeat_ctr: u32,
    // Header +6 ≠ 0: ReplayManager::PlayOnUpdateWithSeeds 0x4526C0 with 6-byte frames.
    debug: bool,
    // +0xD8 RNG state stored by ReplayManager::RecordOnUpdate2 (11 §1.4).
    rng_snap: u16,
}

pub fn register_chain(
    ctx: &mut crate::app::Ctx,
    play: bool,
    st: &crate::player::Stats,
) -> anyhow::Result<(crate::chain::Node, ReplayManager)> {
    use crate::chain::task::{self, Chain};
    // ReplayManager::RegisterChain 0x451F90 sets g_Input and g_InputPrev to 0.
    ctx.w.input.game = [0; crate::core::host::MAX_PLAYERS];
    ctx.w.input.game_prev = [0; crate::core::host::MAX_PLAYERS];
    let debug = play && ctx.w.game.rpy.as_ref().is_some_and(|r| r.debug != 0);
    let mut rt = ReplayManager::new(play, ctx.w.game.stage % 9, debug);
    if !play || debug {
        rt.record_on_update2(&mut ctx.w.rng);
    }
    let t = crate::chain::Node::Replay;
    if play {
        task::add(ctx, Chain::Calc, PLAY_PRIO, TAG_MAIN, t)?;
        task::add(ctx, Chain::Calc, FF_PRIO, TAG_FF, t)?;
    } else {
        record_added_callback(&mut ctx.w.game, st);
        task::add(ctx, Chain::Calc, RECORD_PRIO, TAG_MAIN, t)?;
    }
    // ReplayManager::RecordOnUpdate2: always while recording, during playback only with the debug flag; ReplayManager::RegisterChain also
    // calls it once on linking (above, 11 §1.4).
    if !play || debug {
        task::add(ctx, Chain::Calc, HOOK_PRIO, TAG_HOOK, t)?;
    }
    Ok((t, rt))
}

// Low-dword store of the port's i64 score into a u32 record / file field (same bits as `as u32`).
const fn lo32(v: i64) -> u32 {
    v.cast_unsigned() as u32
}

// ReplayManager::RecordAddedCallback 0x452830 (15 §3.2): the previous record gets the current score, then a new record with the
// dummy word (the debug words at +0x26 / +0x28 are overwritten by frames 1 and 2, so they are not kept).
#[expect(
    clippy::cast_sign_loss,
    reason = "f32 power / lives / bombs → byte by ftol (float→int stays `as`)"
)]
pub(crate) fn record_added_callback(g: &mut crate::gamemanager::Game, st: &crate::player::Stats) {
    let stage = g.stage % 9;
    if g.rpy.is_none() {
        let mut r = new_recording(g.shot, g.difficulty, g.game_flags(), g.card, &g.cfg_bytes());
        r.info[0x11C - HEADER] = clear_status(g);
        g.rpy = Some(r);
    }
    let Some(r) = g.rpy.as_mut() else {
        return;
    };
    // Only the record of the highest stage below this one gets +0 := score (scan 0 .. stage − 1, last non-null).
    if let Some(s) = r.stages[..stage].iter_mut().flatten().last() {
        s.score = lo32(st.score10);
    }
    r.stages[stage] = Some(StageRecord {
        score: 0,
        point_items: st.point_items2,
        graze: st.graze_total.cast_unsigned(),
        extends: st.extends,
        next_extend: st.next_extend,
        max_point: st.max_point,
        gauge: st.gauge,
        seed: g.stage_seed,
        power: st.power as u8,
        lives: st.lives as u8,
        bombs: st.bombs as u8,
        rank: lo8(g.rank.rank),
        b20: st.d0b0,
        spells: lo8(st.spells),
        clock: st.clock as i8,
        inputs: vec![0],
        fps: Vec::new(),
        tail: Vec::new(),
    });
}

// Info +0x11C at record start: 2 if the shot passes 0x43C15F (a no-continue Final B clear on E–L, or shot ≥ 4),
// else 1 if it passes 0x43C23B (a Final A clear on E–L), else 0 (15 §2.4). Read back as the route byte (10 §4).
fn clear_status(g: &crate::gamemanager::Game) -> u8 {
    let t = g.shot as usize % 12;
    if t >= 4 || g.clear_nc[t][..4].iter().any(|m| m & 0x4000 != 0) {
        2
    } else {
        u8::from(g.clear_any[t][..4].iter().any(|m| m & 0x8000 != 0))
    }
}

// Info block at record start: shot, difficulty, "NO NAME", practice flag +0x7B, spell id +0x7C (−1 outside
// spell practice), +0xAE = 0x100, config copy +0xB4.
fn new_recording(shot: u8, diff: i32, flags: GameFlags, card: i16, cfg: &[u8; 60]) -> Replay {
    let mut r = Replay::default();
    let i = &mut r.info;
    i[0x6A - HEADER] = shot;
    i[0x6B - HEADER] = lo8(diff);
    i[0x72 - HEADER..0x79 - HEADER].copy_from_slice(b"NO NAME");
    i[0x7B - HEADER] = u8::from(flags.contains(GameFlags::PRACTICE));
    let id = if flags.contains(GameFlags::SPELL_PRACTICE) {
        card
    } else {
        -1
    };
    i[0x7C - HEADER..0x7E - HEADER].copy_from_slice(&id.to_le_bytes());
    i[0xAE - HEADER..0xB0 - HEADER].copy_from_slice(&0x100u16.to_le_bytes());
    i[0xB4 - HEADER..0xF0 - HEADER].copy_from_slice(cfg);
    r
}

// Replay start from the menu (15 §3.8) or the title demo (12 §2.2): header values, flags, scene 2.
// Flags become replay (| demo), keeping only the unlock bits 15–17 (15 §2.2: playback keeps them).
pub fn start_playback(
    g: &mut crate::gamemanager::Game,
    r: Replay,
    stage: Option<usize>,
    demo: Option<u8>,
) -> bool {
    let Some(stage) = stage.or_else(|| r.first_stage()) else {
        return false;
    };
    g.difficulty = i32::from(r.difficulty().min(4));
    g.shot = r.shot() % 12;
    g.stage = stage;
    g.set_game_flags(g.game_flags() & GameFlags::UNLOCKS | GameFlags::REPLAY);
    let id = r.spell_id();
    if id >= 0 {
        // Only bit 14: bit 0 stays clear in a spell-practice replay.
        g.insert_flags(GameFlags::SPELL_PRACTICE);
        g.card = id;
    }
    if let Some(n) = demo {
        g.insert_flags(GameFlags::DEMO);
        g.demo = n;
        g.demo_frame = 0;
        // Byte 0x164D0B2 = shot % 2 for attract demos (12 §2.2).
        g.demo_shot_bias = r.shot() % 2;
    } else {
        g.demo_shot_bias = 0;
    }
    g.rpy = Some(r);
    g.fresh_start = true;
    g.request(crate::core::types::SceneId::Game);
    true
}

// Back to the menu after playback: the replay record is dropped (port bookkeeping). GameFlags are left alone: bit 3
// survives the 2 → 7 / 2 → 1 switch, `MainMenu::InitTitleScene` clears bits 0, 1, 14 and (demos only) 3 (12 §2.2).
pub fn end_playback(g: &mut crate::gamemanager::Game) {
    g.rpy = None;
}

// ReplayManager::PlayAddedCallback 0x452D60 (11 §3.4, 15 §3.4): stats, rank and seed from the record of the stage being started;
// the score comes from the last present record of a lower stage (kept as is when there is none).
// SetLives and SetPower each consume RNG before Rng::SetSeed(seed) (11 §1.3), hence the order below.
pub fn play_added_callback(
    g: &mut crate::gamemanager::Game,
    st: &mut crate::player::Stats,
    rng: &mut crate::rng::Rng,
) -> Result<()> {
    let stage = g.stage % 9;
    let Some(r) = g.rpy.as_ref() else {
        bail!("no replay loaded")
    };
    // All 60 bytes of info +0xB4 over the gameplay copy *(GM+4), as stored (no field selection, no clamp).
    g.cfg_game.copy_from_slice(r.config());
    let Some(rec) = r.stages[stage].as_ref() else {
        bail!("replay has no record for stage {stage}")
    };
    if let Some(p) = r.stages[..stage].iter().flatten().last() {
        st.score10 = i64::from(p.score);
        st.score_disp = i64::from(p.score);
    }
    st.score_step = 0;
    g.rank.rank = i32::from(rec.rank);
    st.lives = f32::from(rec.lives);
    crate::player::Stats::checksum(rng);
    st.bombs = f32::from(rec.bombs);
    st.set_power(f32::from(rec.power), rng);
    st.graze_total = rec.graze.cast_signed();
    st.point_items2 = rec.point_items;
    st.max_point = rec.max_point;
    st.spells = i32::from(rec.spells);
    st.extends = rec.extends;
    st.next_extend = rec.next_extend;
    st.gauge = rec.gauge;
    st.clock = i32::from(rec.clock);
    st.d0b0 = rec.b20;
    rng.state = rec.seed;
    Ok(())
}

// Scene change out of the game or the result (port): a recording the result dialogue did not save is dropped.
// Tool switch `TH08_REPLAY_SAVE=<1–15>` saves it to that slot with the LSNM name instead.
pub fn finish(ctx: &mut crate::app::Ctx) {
    match ctx.core.replay_save {
        Some(slot) => {
            let mut name = [0; 8];
            name.copy_from_slice(&ctx.w.game.score.lsnm[..8]);
            save_replay(ctx, slot.clamp(1, 15) as usize, &name);
        }
        None => drop(take_recording(
            &mut ctx.w.game,
            crate::core::host::LocalTime::default(),
        )),
    }
}

// SaveReplay("./replay/th8_%.2d.rpy", slot) 0x4531F0 (15 §3.6), called by Result state 13 (16 §2.6).
pub fn save_replay(ctx: &mut crate::app::Ctx, slot: usize, name: &[u8; 8]) -> bool {
    let now = ctx.host.local_time();
    let Some(bytes) = build_save(&mut ctx.w.game, name, &mut ctx.w.rng, now) else {
        return false;
    };
    // Port: built (RNG draws included) but not written when the run keeps no saves (tools, cheats), as score.dat.
    let path = format!("replay/th8_{slot:02}.rpy");
    if ctx.w.game.persist {
        ctx.host.write(&path, &bytes);
        log::info!("replay saved to {path} ({} bytes)", bytes.len());
    }
    true
}

// 15 §3.6: skip tests, then step 1 (date, name, score, slowdown, card name), steps 2–5 (`Replay::encode`) and the
// USER section (15 §3.5). None = nothing to write. `now` = the host's local time (date and プレイ時刻).
pub fn build_save(
    g: &mut crate::gamemanager::Game,
    name: &[u8; 8],
    rng: &mut crate::rng::Rng,
    now: crate::core::host::LocalTime,
) -> Option<Vec<u8>> {
    let mut r = take_recording(g, now)?;
    // Skipped for a normal game on E–L whose config changed since record start, and for a recorded slow mode (+0xD9).
    if !g.practice() && g.diff() != Difficulty::Extra && r.config() != g.cfg_bytes() {
        return None;
    }
    if r.info[0xD9 - HEADER] != 0 {
        return None;
    }
    r.info[0x72 - HEADER..0x7B - HEADER].fill(0);
    r.info[0x72 - HEADER..0x7A - HEADER].copy_from_slice(name);
    // Slowdown % (15 §2.11): the port never drops frames, so x = 1 and the value is 0; +0x114 = % + 1.12 (0x4B7088).
    let slow = 0f32;
    r.info[0x114 - HEADER..0x118 - HEADER].copy_from_slice(&(slow + 1.12).to_le_bytes());
    r.info[0x118 - HEADER..0x11C - HEADER].copy_from_slice(&slow.to_le_bytes());
    let id = r.spell_id();
    if id >= 0 {
        // 48 bytes of the in-memory CATK[id] +0x10 (step 1).
        let c = &g.score.catk[usize::from(id.cast_unsigned()) % crate::scoredat::CARDS].name;
        r.info[0x7E - HEADER..0xAE - HEADER].copy_from_slice(c);
    }
    r.user = user_section(&user_lines(g, &r, slow, now));
    Some(r.encode(rng))
}

// USER lines `key\tvalue` (15 §3.5): キャラ名 table 0x4C7F4C with its U+3000 padding, 難易度 table 0x4C7F30,
// 最終ステージ table 0x4C7FAC (0x453CD1, "Clear" from stage 9 on or with flags bit 4).
fn user_lines(
    g: &crate::gamemanager::Game,
    r: &Replay,
    slow: f32,
    now: crate::core::host::LocalTime,
) -> Vec<(&'static str, String)> {
    const DIFF: [&str; 5] = ["Easy", "Normal", "Hard", "Lunatic", "Extra"];
    const STAGE: [&str; 9] = [
        "Stage 1",
        "Stage 2",
        "Stage 3",
        "Stage 4-uncanny",
        "Stage 4-powerful",
        "Stage 5",
        "Stage 6-Eirin",
        "Stage 6-Kaguya",
        "Extra Stage",
    ];
    let st = &g.stats;
    let id = r.spell_id();
    let last = if id >= 0 {
        (
            "カード名",
            format!("No.{:3} {}", i32::from(id) + 1, r.card_name().decode()),
        )
    } else if g.has(GameFlags::ENDING_OK) {
        ("最終ステージ", "Clear".into())
    } else {
        (
            "最終ステージ",
            STAGE.get(g.stage).copied().unwrap_or("Clear").into(),
        )
    };
    // HSCR +0x84 = human·10000/total (16 §2.2), printed ÷ 100.
    let human = (u64::from(st.rec.human) * 10000)
        .checked_div(u64::from(st.rec.total))
        .unwrap_or(0);
    vec![
        ("プレイヤー名", r.name()),
        ("プレイ時刻", now.datetime()),
        (
            "キャラ名",
            crate::out::builtin::Builtin::Shot(r.shot() % 12).text().into(),
        ),
        ("スコア", format!("{}0", r.score())),
        ("難易度", DIFF[r.difficulty().min(4) as usize].into()),
        last,
        ("ミス回数", st.deaths.to_string()),
        ("ボム回数", st.bombs_used.to_string()),
        ("処理落ち率", format!("{slow:.6}%")),
        ("人間率", format!("{:3.2}％", human as f32 / 100.0)),
        ("ゲームのバージョン", "1.00d".into()),
    ]
}

// "USER", u32 total length (with this 12-byte head), u8 type 0, 3 garbage bytes (written 0); then the Shift-JIS lines
// with CR LF, NUL-terminated and padded to an even length (15 §3.5).
pub fn user_section(lines: &[(&str, String)]) -> Vec<u8> {
    let mut text = String::new();
    for (k, v) in lines {
        text += &format!("{k}\t{v}\r\n");
    }
    let mut body = encoding_rs::SHIFT_JIS.encode(&text).0.into_owned();
    body.push(0);
    if !body.len().is_multiple_of(2) {
        body.push(0);
    }
    let mut out = b"USER".to_vec();
    out.extend(((12 + body.len()) as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(body);
    out
}

pub fn take_recording(g: &mut crate::gamemanager::Game, now: crate::core::host::LocalTime) -> Option<Replay> {
    if g.replay() {
        return None;
    }
    let mut r = g.rpy.take()?;
    let score = lo32(g.stats.score10);
    for s in r.stages.iter_mut().flatten() {
        if s.score == 0 {
            s.score = score;
        }
    }
    if let Some(s) = r.stages.iter_mut().flatten().last() {
        // 0 terminator + 4 uninitialised bytes, written as the demo files' 0xCDCD (15 §3.2).
        s.inputs.extend([0, 0xCDCD, 0xCDCD]);
    }
    put_u32(&mut r.info, 0xB0 - HEADER, score);
    let date = now.date_md();
    let d = &mut r.info[0x6C - HEADER..0x72 - HEADER];
    d.fill(0);
    d[..date.len().min(5)].copy_from_slice(&date.as_bytes()[..date.len().min(5)]);
    Some(r)
}

// The boss test 0x42F1F0 used by fast playback.
fn boss_active(enemies: Option<&crate::enemy::EnemyManager>) -> bool {
    enemies.is_some_and(|e| e.bosses.iter().any(Option::is_some))
}

// ReplayManager::PlayOnUpdate2 0x452490 (15 §3.3): true = restart the calc chain (6). The boss test 0x42F1F0 is made last.
fn play_on_update2(
    flags: GameFlags,
    dialogue: bool,
    speed: u8,
    frame: u32,
    boss: impl FnOnce() -> bool,
) -> bool {
    if !flags.contains(GameFlags::RUNNING) || flags.contains(GameFlags::CLEAR_PANEL) {
        return false;
    }
    if dialogue && frame % 3 != 2 {
        return true;
    }
    speed == 2 && frame % 5 != 4 && !boss()
}

// One playback frame from the input words at `cursor`: (input, next cursor). PlayCalc steps 1 word; PlayCalcDebug
// (header +6 ≠ 0) steps 3 words and reads only the first. QUIRK (15 §3.3): no bound check, the read goes on through
// the image bytes after the words (`tail`, LE u16); past the image (undefined heap in the original) the input is 0.
fn next_frame(words: &[u16], tail: &[u8], cursor: usize, debug: bool) -> (u16, usize) {
    let w = words.get(cursor).copied().unwrap_or_else(|| {
        let o = 2 * (cursor - words.len());
        tail.get(o..o + 2).map_or(0, |b| u16_at(b, 0))
    });
    (w, cursor + if debug { 3 } else { 1 })
}

impl ReplayManager {
    pub(crate) fn new(play: bool, stage: usize, debug: bool) -> Self {
        ReplayManager {
            play,
            stage,
            cursor: 0,
            frame: 0,
            bonus_frames: 0,
            fps_q: 0,
            repeat_ctr: 0,
            debug,
            rng_snap: 0,
        }
    }

    // Test: the state words, for the World clone test.
    #[cfg(test)]
    pub(crate) fn trace(&self) -> [u64; 7] {
        [
            u64::from(self.play),
            self.cursor as u64,
            u64::from(self.frame),
            u64::from(self.bonus_frames),
            self.fps_q as u64,
            u64::from(self.repeat_ctr),
            u64::from(self.rng_snap),
        ]
    }

    // ReplayManager::RecordOnUpdate 0x452310 (15 §3.2): runs after the game objects, so frame n's input is the raw word sampled at
    // the end of frame n − 1.
    pub(crate) fn record_on_update(
        &mut self,
        g: &mut crate::gamemanager::Game,
        i: &mut crate::unsorted::Input,
    ) {
        if !g.has(GameFlags::RUNNING) {
            return;
        }
        i.game_prev = i.game;
        i.game[0] = i.held;
        // Step 2: slow mode records nothing (App+0x1A4 bit 3 is never set in retail code).
        // The slow byte is +0x25 of the gameplay config copy `*(GM+4)`.
        if g.game_slow() != 0 {
            return;
        }
        // Step 3: at most 3 frames are recorded during the stage-clear bonus (flags bit 9).
        if g.has(GameFlags::CLEAR_PANEL) {
            if self.bonus_frames > 2 {
                return;
            }
            self.bonus_frames += 1;
        }
        let raw = i.held;
        let Some(s) = g.rpy.as_mut().and_then(|r| r.stages[self.stage].as_mut()) else {
            return;
        };
        s.inputs.push(raw);
        if self.frame.is_multiple_of(30) {
            let q = self.fps_q;
            // Overlapping two-byte write: fps[q] = fps_now | flag (always 0), fps[q+1] = fps_now (step 5).
            // No fps meter: sample 0 is the carried fps_now, later samples 60, which a meter window at 60 fps
            // has stored into fps_now by then.
            if q > 0 {
                g.replay_fps = 60;
            }
            s.fps.resize(q + 2, 0);
            s.fps[q] = g.replay_fps;
            s.fps[q + 1] = g.replay_fps;
            self.fps_q += 1;
        }
        self.frame += 1;
    }

    // ReplayManager::RecordOnUpdate2 0x4522A0 (11 §1.4): +0xD8 := RNG state, RNG call counter := 0. Nothing reads either; the
    // statistics word +0xDA and GM+0x3DB98 it also clears are never read either and not kept.
    pub(crate) fn record_on_update2(&mut self, rng: &mut crate::rng::Rng) {
        self.rng_snap = rng.state;
        rng.counter = 0;
    }

    // ReplayManager::PlayOnUpdate 0x452550 (15 §3.3): input substitution and the key-repeat emulation; not during the clear bonus.
    // The first word read is the dummy 0, matching the one-frame latency of recording.
    // ReplayManager::PlayOnUpdateWithSeeds 0x4526C0 (15 §3.1) is the same with the input read through cursor +0x78 in 6-byte steps.
    pub(crate) fn play_on_update(&mut self, g: &mut crate::gamemanager::Game, i: &mut crate::unsorted::Input) {
        // The slow byte is +0x25 of the gameplay config copy `*(GM+4)`.
        if !g.has(GameFlags::RUNNING) || g.game_slow() != 0 || g.has(GameFlags::CLEAR_PANEL) {
            return;
        }
        let (words, tail) = g
            .rpy
            .as_ref()
            .and_then(|r| r.stages[self.stage].as_ref())
            .map_or((&[][..], &[][..]), |s| (&s.inputs[..], &s.tail[..]));
        let (w, next) = next_frame(words, tail, self.cursor, self.debug);
        self.cursor = next;
        i.game_prev = i.game;
        i.game[0] = w;
        i.repeat = false;
        if i.game[0] == i.game_prev[0] {
            if self.repeat_ctr > 29 {
                i.repeat = self.repeat_ctr & 7 == 0;
                if self.repeat_ctr > 37 {
                    self.repeat_ctr = 30;
                }
            }
            self.repeat_ctr += 1;
        } else {
            self.repeat_ctr = 0;
        }
        if self.frame.is_multiple_of(30) {
            // QUIRK: playback reads byte q + 1 (one sample ahead).
            let b = g
                .rpy
                .as_ref()
                .and_then(|r| r.stages[self.stage].as_ref())
                .and_then(|s| s.fps.get(self.fps_q + 1).copied())
                .unwrap_or(60);
            g.replay_fps = b & 0x7F;
            g.replay_fps_red = b >> 7 != 0;
            self.fps_q += 1;
        }
        self.frame += 1;
    }
}

// Chain nodes of `GameManager.replay` (calc prio PLAY / FF / RECORD / HOOK): stateless forwarder.
pub struct ReplayTask;

impl crate::chain::task::Task<crate::app::Ctx> for ReplayTask {
    fn calc(&mut self, ctx: &mut crate::app::Ctx, tag: u8) -> crate::chain::task::Ret {
        use crate::chain::task::Ret;
        let r = ctx.w.gm.as_deref_mut().and_then(|g| g.replay.as_mut());
        let r = r.expect("no replay object");
        match (r.play, tag) {
            (_, TAG_HOOK) => r.record_on_update2(&mut ctx.w.rng),
            (false, _) => r.record_on_update(&mut ctx.w.game, &mut ctx.w.input),
            (true, TAG_MAIN) => r.play_on_update(&mut ctx.w.game, &mut ctx.w.input),
            // ReplayManager::PlayOnUpdate2 0x452490 (15 §3.3); `replay_ff` = false is a tool switch that disables both restarts.
            // Only with flags bit 2 set and bit 9 clear; both tests use the replay frame counter +0: skippable dialogue
            // first, the fast test (speed byte 2) only when it does not restart.
            (true, _) => {
                let g = &ctx.w.game;
                if g.replay_ff
                    && play_on_update2(
                        g.game_flags(),
                        g.dialogue_skippable,
                        g.replay_speed,
                        r.frame,
                        || boss_active(ctx.w.enemies.as_deref()),
                    )
                {
                    return Ret::Restart;
                }
            }
        }
        Ret::Next
    }
}

// .rpy replay files (15 §3.4–§3.7, 11 §6): header, info block, per-stage records; load and save codec.

use crate::file::ByteSource;
use crate::lzss::{lzss_compress, lzss_decompress};
use crate::file::{Reader, Truncated};
use crate::scoredat::{EXE_SIZE, EXE_SUM, exe_check_in};
use crate::textsurface::SjisStr;

#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("not a th08 replay")]
    NotReplay,
    #[error("replay size")]
    Size,
    #[error("replay checksum")]
    Checksum,
    #[error("replay too short")]
    TooShort,
    #[error("replay recorded in slow mode")]
    SlowMode,
    #[error("replay exe check")]
    ExeCheck,
    #[error("replay stage {0} record")]
    StageRecord(usize),
    #[error("replay: {0}")]
    Truncated(#[from] Truncated),
}

pub type ReplayResult<T> = std::result::Result<T, ReplayError>;

// File header size, end of the info block, stage record header size and checksum base.
pub const HEADER: usize = 0x68;
pub const INFO: usize = 0x134;
pub const REC: usize = 0x24;
const CHECK_BASE: u32 = 0x3F00_0318;

// Stage record, 0x24-byte header + input words + fps bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageRecord {
    // +0x00 score ÷10 at the end of this stage (filled when the next stage starts or at finish).
    pub score: u32,
    pub point_items: i32,
    pub graze: u32,
    pub extends: i32,
    pub next_extend: i32,
    pub max_point: i32,
    pub gauge: i16,
    // +0x1A stage_seed (11 §1.3).
    pub seed: u16,
    pub power: u8,
    pub lives: u8,
    pub bombs: u8,
    // +0x1F rank byte 0x164D334; +0x20 the byte 0x164D0B0.
    pub rank: u8,
    pub b20: u8,
    pub spells: u8,
    pub clock: i8,
    // Input words from the dummy word on (15 §3.2); fps bytes as stored (one per 30 frames, bit 7 = flag).
    pub inputs: Vec<u16>,
    pub fps: Vec<u8>,
    // Image bytes after the input words to the end of the decompressed image; playback reads on into them (15 §3.3).
    pub tail: Vec<u8>,
}

impl StageRecord {
    // `b` runs from the record header to its fps stream; +0x23 is padding.
    fn parse(b: &[u8]) -> std::result::Result<Self, Truncated> {
        let mut r = Reader::new(b);
        Ok(Self {
            score: r.u32()?,
            point_items: r.i32()?,
            graze: r.u32()?,
            extends: r.i32()?,
            next_extend: r.i32()?,
            max_point: r.i32()?,
            gauge: r.i16()?,
            seed: r.u16()?,
            power: r.u8()?,
            lives: r.u8()?,
            bombs: r.u8()?,
            rank: r.u8()?,
            b20: r.u8()?,
            spells: r.u8()?,
            clock: r.u8()?.cast_signed(),
            inputs: r
                .seek(REC)
                .bytes(b.len().saturating_sub(REC))?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u16::from_le_bytes(c))
                .collect(),
            fps: Vec::new(),
            tail: Vec::new(),
        })
    }

    fn header(&self) -> [u8; REC] {
        let mut h = [0; REC];
        put_u32(&mut h, 0, self.score);
        put_u32(&mut h, 4, self.point_items.cast_unsigned());
        put_u32(&mut h, 8, self.graze);
        put_u32(&mut h, 0x0C, self.extends.cast_unsigned());
        put_u32(&mut h, 0x10, self.next_extend.cast_unsigned());
        put_u32(&mut h, 0x14, self.max_point.cast_unsigned());
        h[0x18..0x1A].copy_from_slice(&self.gauge.to_le_bytes());
        h[0x1A..0x1C].copy_from_slice(&self.seed.to_le_bytes());
        h[0x1C] = self.power;
        h[0x1D] = self.lives;
        h[0x1E] = self.bombs;
        h[0x1F] = self.rank;
        h[0x20] = self.b20;
        h[0x21] = self.spells;
        h[0x22] = self.clock.cast_unsigned();
        h
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    // File header +6, debug-frame flag (15 §3.1); retail files have 0.
    pub debug: u8,
    // Info block 0x68..0x134 of the image (date, name, card, config copy, slowdown, …).
    pub info: Vec<u8>,
    pub stages: [Option<StageRecord>; 9],
    // Header +0x44, the stage-0 fps-stream offset; also read by the replay menu's stage-skip quirk (15 §3.8).
    pub fps0: u32,
    // Raw "USER" section after the file size, kept as read.
    pub user: Vec<u8>,
}

impl Default for Replay {
    // Info constants: +0x69 = 100, +0x120 = 30 (fps interval), exe size/sum and tag "0100d" (15 §2.10).
    fn default() -> Self {
        let mut info = vec![0; INFO - HEADER];
        info[1] = 100;
        put_u32(&mut info, 0x120 - HEADER, 30);
        put_u32(&mut info, 0x124 - HEADER, EXE_SIZE);
        put_u32(&mut info, 0x128 - HEADER, EXE_SUM);
        info[0x12C - HEADER..0x131 - HEADER].copy_from_slice(b"0100d");
        Self {
            debug: 0,
            info,
            stages: Default::default(),
            fps0: 0,
            user: Vec::new(),
        }
    }
}

// From header +0x18 on, b += key, key += 7 (u8); decrypt subtracts the same sequence.
fn crypt(b: &mut [u8], mut key: u8, decrypt: bool) {
    for c in b {
        *c = if decrypt {
            c.wrapping_sub(key)
        } else {
            c.wrapping_add(key)
        };
        key = key.wrapping_add(7);
    }
}

impl Replay {
    pub fn shot(&self) -> u8 {
        self.info[0x6A - HEADER]
    }
    pub fn difficulty(&self) -> u8 {
        self.info[0x6B - HEADER]
    }
    pub fn date(&self) -> String {
        cstr(&self.info[0x6C - HEADER..0x72 - HEADER])
    }
    pub fn name(&self) -> String {
        cstr(&self.info[0x72 - HEADER..0x7B - HEADER])
    }
    pub fn practice(&self) -> bool {
        self.info[0x7B - HEADER] != 0
    }
    pub fn spell_id(&self) -> i16 {
        u16_at(&self.info, 0x7C - HEADER).cast_signed()
    }
    pub fn score(&self) -> u32 {
        u32_at(&self.info, 0xB0 - HEADER)
    }
    pub fn config(&self) -> &[u8] {
        &self.info[0xB4 - HEADER..0xF0 - HEADER]
    }
    pub fn slowdown(&self) -> f32 {
        f32::from_bits(u32_at(&self.info, 0x118 - HEADER))
    }
    pub fn first_stage(&self) -> Option<usize> {
        self.stages.iter().position(Option::is_some)
    }

    // ValidateReplay 0x451D90: magic + version 6, decrypt from 0x18 with key +0x15, checksum, LZSS, then the
    // slow-mode and exe-check rejects (step 5: ExeCheck of info +0x12C tag, +0x124 size, +0x128 sum, 15 §2.10).
    // `ver_list` is the boot-loaded version list, None = not loaded (pass).
    pub fn validate_replay(file: &[u8], ver_list: Option<&[u8]>) -> ReplayResult<Self> {
        if file.len() < HEADER || &file[..4] != b"T8RP" || u16_at(file, 4) != 6 {
            return Err(ReplayError::NotReplay);
        }
        let size = (u32_at(file, 0x0C) as usize).min(file.len());
        if size < HEADER {
            return Err(ReplayError::Size);
        }
        let mut b = file[..size].to_vec();
        crypt(&mut b[0x18..], file[0x15], true);
        let sum = b[0x15..]
            .iter()
            .fold(CHECK_BASE, |a, &c| a.wrapping_add(u32::from(c)));
        if sum != u32_at(&b, 0x10) {
            return Err(ReplayError::Checksum);
        }
        let csize = (u32_at(&b, 0x18) as usize).min(b.len() - HEADER);
        let dsize = u32_at(&b, 0x1C) as usize;
        let mut img = b[..HEADER].to_vec();
        img.extend(lzss_decompress(&b[HEADER..HEADER + csize], dsize));
        if img.len() < INFO {
            return Err(ReplayError::TooShort);
        }
        let info = img[HEADER..INFO].to_vec();
        if info[0xD9 - HEADER] != 0 {
            return Err(ReplayError::SlowMode);
        }
        if !exe_check_in(
            ver_list,
            &info[0x12C - HEADER..0x134 - HEADER],
            u32_at(&info, 0x124 - HEADER),
            u32_at(&info, 0x128 - HEADER),
        ) {
            return Err(ReplayError::ExeCheck);
        }
        // Header +0x20[9] record offsets and +0x44[9] fps offsets, in image coordinates (0 = stage not played).
        let offs: Vec<usize> = (0..9)
            .map(|i| u32_at(&img, 0x20 + 4 * i) as usize)
            .collect();
        let fps: Vec<usize> = (0..9)
            .map(|i| u32_at(&img, 0x44 + 4 * i) as usize)
            .collect();
        let next_used = |at: usize| -> usize {
            offs.iter()
                .chain(fps.iter())
                .copied()
                .filter(|&p| p > at)
                .min()
                .unwrap_or(img.len())
                .min(img.len())
        };
        let mut stages: [Option<StageRecord>; 9] = Default::default();
        for i in 0..9 {
            let o = offs[i];
            if o == 0 {
                continue;
            }
            // Original images store all stage records then their fps streams; `encode` interleaves them.
            // Each section runs to the next used offset of either kind (in image order).
            let f = next_used(o);
            if o.saturating_add(REC) > f {
                return Err(ReplayError::StageRecord(i));
            }
            let mut r = StageRecord::parse(&img[o..f])?;
            if fps[i] > o && fps[i] < img.len() {
                let end = next_used(fps[i]);
                r.fps = img[fps[i]..end].to_vec();
            }
            r.tail = img[o + REC + 2 * r.inputs.len()..].to_vec();
            stages[i] = Some(r);
        }
        Ok(Self {
            debug: file[6],
            info,
            stages,
            fps0: fps[0] as u32,
            user: file[size..].to_vec(),
        })
    }

    pub fn clear_status(&self) -> u8 {
        self.info[0x11C - HEADER]
    }
    pub fn card_name(&self) -> SjisStr<'_> {
        let c = &self.info[0x7E - HEADER..0xAE - HEADER];
        SjisStr(&c[..c.iter().position(|&b| b == 0).unwrap_or(c.len())])
    }

    // SaveReplay image/compress/checksum/encrypt. 3 RNG draws in this order:
    // key byte, info +0x68, header +0x14 (Rng::GetRandomU16InRange(256) each). `user` is appended as is.
    pub fn encode(&mut self, rng: &mut impl ByteSource) -> Vec<u8> {
        let key = rng.next_byte();
        self.info[0] = rng.next_byte();
        let r14 = rng.next_byte();
        let mut img = vec![0u8; HEADER];
        img.extend(&self.info);
        for (i, s) in self.stages.iter().enumerate() {
            let Some(s) = s else { continue };
            let at = img.len() as u32;
            put_u32(&mut img, 0x20 + 4 * i, at);
            let h = s.header();
            img.extend(h);
            for w in &s.inputs {
                img.extend(w.to_le_bytes());
            }
            let at = img.len() as u32;
            put_u32(&mut img, 0x44 + 4 * i, at);
            img.extend(&s.fps);
        }
        let comp = lzss_compress(&img[HEADER..]);
        let mut f = img[..HEADER].to_vec();
        f[..4].copy_from_slice(b"T8RP");
        f[4..6].copy_from_slice(&6u16.to_le_bytes());
        f[6] = self.debug;
        put_u32(&mut f, 0x0C, (HEADER + comp.len()) as u32);
        f[0x14] = r14;
        f[0x15] = key.wrapping_add(0x40);
        put_u32(&mut f, 0x18, comp.len() as u32);
        put_u32(&mut f, 0x1C, (img.len() - HEADER) as u32);
        f.extend(comp);
        // Checksum over [0x15, 0x68) + the compressed body, before encryption.
        let sum = f[0x15..]
            .iter()
            .fold(CHECK_BASE, |a, &c| a.wrapping_add(u32::from(c)));
        put_u32(&mut f, 0x10, sum);
        let k = f[0x15];
        crypt(&mut f[0x18..], k, false);
        f.extend(&self.user);
        f
    }
}

fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

#[cfg(test)]
mod replay_format_tests {
    use super::*;
    use crate::scoredat::VER_LIST_NAME;

    // A built replay round-trips; a broken checksum and a slow-mode record are rejected.
    #[test]
    fn encode_round_trip() {
        let mut r = Replay::default();
        r.info[0x6A - HEADER] = 3;
        r.info[0x72 - HEADER..0x7A - HEADER].copy_from_slice(b"TESTER  ");
        r.info[0x7E - HEADER..0x82 - HEADER].copy_from_slice(b"Card");
        r.stages[1] = Some(StageRecord {
            score: 1234,
            seed: 77,
            inputs: vec![0, 1, 2, 3],
            fps: vec![60, 60],
            ..Default::default()
        });
        r.user = b"USER\x0c\0\0\0\0\0\0\0".to_vec();
        let mut rng = crate::core::testdata::Counter(9, 0);
        let f = r.clone().encode(&mut rng);
        assert_eq!(rng.1, 3);
        let p = Replay::validate_replay(&f, None).unwrap();
        assert_eq!(
            (p.shot(), p.name().as_str(), p.card_name().as_bytes()),
            (3, "TESTER  ", &b"Card"[..])
        );
        assert_eq!(p.first_stage(), Some(1));
        let s = p.stages[1].as_ref().unwrap();
        assert_eq!(
            (s.score, s.seed, &s.inputs[..], &s.fps[..]),
            (1234, 77, &[0, 1, 2, 3][..], &[60, 60][..])
        );
        assert_eq!(p.user, r.user);
        let mut bad = f.clone();
        bad[0x70] ^= 1;
        assert!(matches!(
            Replay::validate_replay(&bad, None),
            Err(ReplayError::Checksum)
        ));
        r.info[0xD9 - HEADER] = 1;
        let f = r.encode(&mut rng);
        assert!(matches!(
            Replay::validate_replay(&f, None),
            Err(ReplayError::SlowMode)
        ));
    }

    // Edits the decrypted file and recomputes the checksum, as an attacker could.
    fn reseal(f: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut b = f.to_vec();
        let k = b[0x15];
        crypt(&mut b[0x18..], k, true);
        edit(&mut b);
        let sum = b[0x15..]
            .iter()
            .fold(CHECK_BASE, |a, &c| a.wrapping_add(u32::from(c)));
        put_u32(&mut b, 0x10, sum);
        crypt(&mut b[0x18..], k, false);
        b
    }

    #[test]
    fn hostile_length_fields() {
        let mut r = Replay::default();
        r.stages[0] = Some(StageRecord {
            inputs: vec![0, 1],
            fps: vec![60],
            ..Default::default()
        });
        let f = r.encode(&mut crate::core::testdata::Counter(1, 0));
        assert!(Replay::validate_replay(&f, None).is_ok());
        let huge = reseal(&f, |b| put_u32(b, 0x1C, u32::MAX));
        assert!(Replay::validate_replay(&huge, None).is_ok());
        for v in [1, 0x67, 0x134, 0x7FFF_FFFF, u32::MAX] {
            for at in [0x20, 0x44, 0x24, 0x48] {
                let g = reseal(&f, |b| put_u32(b, at, v));
                let _ = Replay::validate_replay(&g, None);
            }
        }
        let g = reseal(&f, |b| put_u32(b, 0x18, u32::MAX));
        let _ = Replay::validate_replay(&g, None);
    }

    #[test]
    fn demos() {
        let Some(ar) = crate::core::testdata::archive() else {
            return;
        };
        // Demo 0 has the listed 1.00a tag/size/sum, demos 1–3 the tag "debug": all pass ExeCheck (15 §2.10).
        let ver = ar.read(VER_LIST_NAME).unwrap();
        let frames = [11083, 0, 0, 0];
        for (n, &want) in frames.iter().enumerate() {
            let f = ar.read(&format!("demorpy{n}.rpy")).unwrap();
            let r = Replay::validate_replay(&f, Some(&ver)).unwrap();
            let st = r.first_stage().unwrap();
            let s = r.stages[st].as_ref().unwrap();
            assert_eq!(s.inputs[0], 0, "dummy word");
            assert!(s.inputs.iter().all(|w| w & !0x1FFF == 0 || *w == 0xCDCD));
            if want != 0 {
                assert!(s.inputs.len() >= want);
            }
            let mut c = r.clone();
            let enc = c.encode(&mut crate::core::testdata::Counter(3, 0));
            assert_eq!(Replay::validate_replay(&enc, Some(&ver)).unwrap().stages, r.stages);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    // 12 §2.2: the switch back to the menu keeps every GameFlags bit (bit 3 is cleared by the menu).
    #[test]
    fn end_playback_keeps_flags() {
        let mut g = crate::gamemanager::Game::default();
        let f =
            crate::gamemanager::F_REPLAY | crate::gamemanager::F_SPELL_PRACTICE | crate::gamemanager::F_DEMO;
        g.flags = f;
        end_playback(&mut g);
        assert_eq!((g.flags, g.rpy.is_none()), (f, true));
        g.flags = 0;
    }

    // 11 §1.4: the hook stores the RNG state at +0xD8 and resets the call counter, leaving the state.
    #[test]
    fn frame_hook_snapshots_rng() {
        let mut t = ReplayManager {
            play: false,
            stage: 0,
            cursor: 0,
            frame: 0,
            bonus_frames: 0,
            fps_q: 0,
            repeat_ctr: 0,
            debug: false,
            rng_snap: 0,
        };
        let mut rng = crate::rng::Rng::seeded(0x1234);
        rng.get_random_u32();
        let s = rng.state;
        t.record_on_update2(&mut rng);
        // The trace count (`total`) is not reset by the hook.
        assert_eq!(
            (t.rng_snap, rng.state, rng.counter, rng.total),
            (s, s, 0, 2)
        );
    }

    // 15 §3.1: PlayCalc reads every word; PlayCalcDebug reads only the first word of each 6-byte step.
    #[test]
    fn playback_frame_words() {
        let w = [0, 0, 0x55, 0x11, 9, 0x66];
        assert_eq!(next_frame(&w, &[], 0, false), (0, 1));
        assert_eq!(next_frame(&w, &[], 3, false), (0x11, 4));
        assert_eq!(next_frame(&w, &[], 0, true), (0, 3));
        assert_eq!(next_frame(&w, &[], 3, true), (0x11, 6));
        assert_eq!(next_frame(&w, &[], 6, true), (0, 9));
        assert_eq!(next_frame(&w, &[], 6, false), (0, 7));
        // Past the words the read continues into the following image bytes, then 0.
        let t = [0x05, 0x01, 0xBD, 0x05, 0x70];
        assert_eq!(next_frame(&w, &t, 6, false), (0x0105, 7));
        assert_eq!(next_frame(&w, &t, 7, false), (0x05BD, 8));
        assert_eq!(next_frame(&w, &t, 8, false), (0, 9));
    }

    // 15 §3.2: a stage start sets +0 := score only on the highest recorded stage below it.
    #[test]
    fn stage_start_scores_previous_record() {
        let mut g = crate::gamemanager::Game::default();
        let mut st = crate::player::Stats::default();
        let mut r = Replay::default();
        r.stages[0] = Some(StageRecord {
            score: 11,
            ..Default::default()
        });
        r.stages[2] = Some(StageRecord {
            score: 22,
            ..Default::default()
        });
        r.stages[5] = Some(StageRecord {
            score: 55,
            ..Default::default()
        });
        g.rpy = Some(r);
        g.stage = 4;
        st.score10 = 777;
        record_added_callback(&mut g, &st);
        let s: Vec<_> = g
            .rpy
            .unwrap()
            .stages
            .iter()
            .map(|s| s.as_ref().map(|s| s.score))
            .collect();
        assert_eq!(
            s,
            [
                Some(11),
                None,
                Some(777),
                None,
                Some(0),
                Some(55),
                None,
                None,
                None
            ]
        );
    }

    // 11 §3.4: all 60 config bytes go over the gameplay copy unclamped; the App config is untouched.
    #[test]
    fn stage_load_copies_config() {
        let mut g = crate::gamemanager::Game::default();
        let mut st = crate::player::Stats::default();
        let mut rng = crate::rng::Rng::default();
        let mut r = Replay::default();
        r.stages[0] = Some(StageRecord::default());
        let cfg: Vec<u8> = (0..60u8).map(|i| i.wrapping_mul(37) ^ 0xA5).collect();
        r.info[0xB4 - HEADER..0xF0 - HEADER].copy_from_slice(&cfg);
        g.rpy = Some(r);
        g.stage = 0;
        let live = g.cfg;
        play_added_callback(&mut g, &mut st, &mut rng).unwrap();
        assert_eq!(g.cfg_game[..], cfg[..]);
        assert_eq!(g.cfg, live);
    }

    // 15 §3.8: a spell-practice replay starts with bit 14 and bit 3, bit 0 clear.
    #[test]
    fn spell_practice_playback_flags() {
        use crate::gamemanager::*;
        let mut g = Game::default();
        g.flags = F_PRACTICE;
        let mut r = Replay::default();
        r.stages[0] = Some(StageRecord::default());
        r.info[0x7C - HEADER..0x7E - HEADER].copy_from_slice(&5i16.to_le_bytes());
        assert_eq!(r.spell_id(), 5);
        assert!(start_playback(&mut g, r, None, None));
        assert_eq!(
            g.flags & (F_PRACTICE | F_SPELL_PRACTICE | F_REPLAY),
            F_SPELL_PRACTICE | F_REPLAY
        );
        assert_eq!(g.card, 5);
    }

    // 15 §3.5 / §3.6: a saved replay parses back with the same header fields, USER section appended.
    #[test]
    fn save_parses_back() {
        let mut g = crate::gamemanager::Game::default();
        g.shot = 3;
        g.difficulty = 2;
        g.clear_nc[3][1] |= 0x4000;
        let st = crate::player::Stats {
            d0b0: 7,
            ..Default::default()
        };
        record_added_callback(&mut g, &st);
        let rec = g.rpy.as_mut().unwrap().stages[0].as_mut().unwrap();
        rec.inputs.extend([1, 2, 3]);
        g.stats.score10 = 123_456;
        let now = crate::core::host::LocalTime {
            year: 2026,
            month: 11,
            day: 3,
            hour: 12,
            minute: 34,
            second: 56,
        };
        let f = build_save(&mut g, b"TESTER  ", &mut crate::rng::Rng::seeded(5), now).unwrap();
        assert!(g.rpy.is_none());
        let r = validate_replay(&f, None).unwrap();
        assert_eq!((r.shot(), r.difficulty()), (3, 2));
        assert_eq!(r.name(), "TESTER  ");
        assert_eq!(r.date(), now.date_md());
        assert_eq!(r.score(), 123_456);
        assert!(!r.practice());
        assert_eq!(r.spell_id(), -1);
        assert_eq!(r.clear_status(), 2);
        assert_eq!(r.config(), g.cfg_bytes());
        assert_eq!(r.slowdown(), 0.0);
        assert_eq!(
            r.info[0x114 - HEADER..0x118 - HEADER],
            1.12f32.to_le_bytes()
        );
        assert_eq!(r.info[0x120 - HEADER], 30);
        assert_eq!(&r.info[0x12C - HEADER..0x131 - HEADER], b"0100d");
        let s = r.stages[0].as_ref().unwrap();
        assert_eq!(s.b20, 7);
        assert_eq!(s.score, 123_456);
        assert_eq!(s.inputs, [0, 1, 2, 3, 0, 0xCDCD, 0xCDCD]);
        // USER: "USER", total length, type 0; Shift-JIS lines, NUL-terminated, even length.
        let u = &r.user;
        assert_eq!(&u[..4], b"USER");
        assert_eq!(u32_at(u, 4) as usize, u.len());
        assert_eq!((u[8], u.len() % 2, *u.last().unwrap()), (0, 0, 0));
        let text = crate::textsurface::decode(&u[12..]);
        assert!(text.starts_with("プレイヤー名\tTESTER  \r\n"));
        assert!(text.contains("スコア\t1234560\r\n"));
        assert!(text.contains("ゲームのバージョン\t1.00d\r\n"));
    }

    // 15 §3.6: spell practice fills the card name +0x7E; a changed config (normal game, E–L) or a recorded slow mode
    // skips the save.
    #[test]
    fn save_card_name_and_skips() {
        use crate::gamemanager::*;
        let mut g = Game::default();
        g.flags = F_PRACTICE | F_SPELL_PRACTICE;
        g.card = 5;
        g.score.catk[5].name[..4].copy_from_slice(b"Card");
        record_added_callback(&mut g, &crate::player::Stats::default());
        let r = validate_replay(
            &build_save(
                &mut g,
                b"A       ",
                &mut crate::rng::Rng::default(),
                crate::core::host::LocalTime::default(),
            )
            .unwrap(),
            None,
        )
        .unwrap();
        assert_eq!((r.spell_id(), r.card_name().as_bytes()), (5, &b"Card"[..]));
        assert!(crate::textsurface::decode(&r.user).contains("カード名\tNo.  6 Card\r\n"));

        let mut g = Game::default();
        record_added_callback(&mut g, &crate::player::Stats::default());
        g.cfg.slow ^= 1;
        assert!(
            build_save(
                &mut g,
                b"A       ",
                &mut crate::rng::Rng::default(),
                crate::core::host::LocalTime::default()
            )
            .is_none()
        );

        let mut g = Game::default();
        g.difficulty = 4;
        record_added_callback(&mut g, &crate::player::Stats::default());
        g.rpy.as_mut().unwrap().info[0xD9 - HEADER] = 1;
        assert!(
            build_save(
                &mut g,
                b"A       ",
                &mut crate::rng::Rng::default(),
                crate::core::host::LocalTime::default()
            )
            .is_none()
        );
    }

    // 15 §3.3: ReplayManager::PlayOnUpdate2 gate (bit 2 set, bit 9 clear), dialogue test first, fast test only otherwise.
    #[test]
    fn fast_forward_order() {
        const F_RUNNING: GameFlags = GameFlags::RUNNING;
        let no_boss = || false;
        assert!(!play_on_update2(GameFlags::empty(), true, 2, 0, no_boss));
        assert!(!play_on_update2(
            F_RUNNING | GameFlags::CLEAR_PANEL,
            true,
            2,
            0,
            no_boss
        ));
        // Dialogue: restart unless frame % 3 == 2; the boss test is not made then.
        assert!(play_on_update2(F_RUNNING, true, 0, 0, || panic!(
            "boss tested"
        )));
        assert!(!play_on_update2(F_RUNNING, true, 0, 2, no_boss));
        // frame 2: dialogue lets it through (2 % 3 == 2), fast restarts (2 % 5 ≠ 4); frame 29: neither.
        assert!(play_on_update2(F_RUNNING, true, 2, 2, no_boss));
        assert!(!play_on_update2(F_RUNNING, true, 2, 29, no_boss));
        assert!(play_on_update2(F_RUNNING, false, 2, 3, no_boss));
        assert!(!play_on_update2(F_RUNNING, false, 2, 4, no_boss));
        assert!(!play_on_update2(F_RUNNING, false, 2, 3, || true));
        assert!(!play_on_update2(F_RUNNING, false, 1, 3, no_boss));
    }

    // 15 §3.5: キャラ名 keeps its U+3000 padding, as in demo 0's USER text; stage ≥ 9 prints "Clear".
    #[test]
    fn user_chara_padding() {
        let mut g = crate::gamemanager::Game::default();
        g.stage = 9;
        record_added_callback(&mut g, &crate::player::Stats::default());
        let r = g.rpy.clone().unwrap();
        let l = user_lines(&g, &r, 0.0, crate::core::host::LocalTime::default());
        assert_eq!(l[2], ("キャラ名", "霊夢＆紫　　　　".into()));
        assert_eq!(l[5], ("最終ステージ", "Clear".into()));
        let Some(ar) = crate::core::testdata::archive() else {
            return;
        };
        let ver = ar.read(crate::scoredat::VER_LIST_NAME).unwrap();
        let d = validate_replay(&ar.read("demorpy0.rpy").unwrap(), Some(&ver)).unwrap();
        let text = crate::textsurface::decode(&d.user);
        let want = crate::out::builtin::Builtin::Shot(d.shot() % 12).text();
        assert!(text.contains(&format!("キャラ名\t{want}\r\n")), "{text}");
    }

    // Kauri upstream replay fixtures (tools/replays): all three validate with the retail exe-check fields.
    #[test]
    fn kauri_replay_fixtures_validate() {
        let cases: [(&str, &[u8], &str, u32); 3] = [
            (
                "hiscore_entry_th8_01.rpy",
                include_bytes!("../tools/replays/hiscore_entry_th8_01.rpy"),
                "PN      ",
                30_662,
            ),
            (
                "hiscore_entry_start_th8_01.rpy",
                include_bytes!("../tools/replays/hiscore_entry_start_th8_01.rpy"),
                "PO      ",
                3_162,
            ),
            (
                "gameover_save_th8_02.rpy",
                include_bytes!("../tools/replays/gameover_save_th8_02.rpy"),
                "PO      ",
                3_162,
            ),
        ];
        for (label, bytes, name, score) in cases {
            let r = validate_replay(bytes, None)
                .unwrap_or_else(|e| panic!("{label}: {e}"));
            assert_eq!(r.name(), name, "{label}");
            assert_eq!(r.score(), score, "{label}");
            assert_eq!((r.shot(), r.difficulty()), (0, 1), "{label}");
            assert!(!r.practice(), "{label}");
            assert_eq!(r.first_stage(), Some(0), "{label}");
            assert_eq!(r.stages.iter().filter(|s| s.is_some()).count(), 1, "{label}");
            assert_eq!(&r.user[..4], b"USER", "{label}");
            let stage = r.stages[0].as_ref().unwrap();
            assert!(!stage.inputs.is_empty() && !stage.fps.is_empty(), "{label}");

            // Re-encode with a controlled RNG and validate the freshly encrypted/LZSS-compressed file.
            let mut copy = r.clone();
            let encoded = copy.encode(&mut crate::rng::Rng::seeded(1));
            let again = validate_replay(&encoded, None)
                .unwrap_or_else(|e| panic!("{label} re-encoded: {e}"));
            assert_eq!(again.name(), r.name(), "{label} re-encoded");
            assert_eq!(again.score(), r.score(), "{label} re-encoded");
            assert_eq!(again.stages, r.stages, "{label} re-encoded");
            assert_eq!(again.user, r.user, "{label} re-encoded");
        }
    }

    // User-provided full Normal Youmu 6A clear (tools/replays): parses with six stage records.
    #[test]
    fn community_fullrun_replay_validates() {
        let r = validate_replay(
            include_bytes!("../tools/replays/th8_udaaab.rpy"),
            None,
        )
        .unwrap();
        assert_eq!(r.name(), "L       ");
        assert_eq!(r.score(), 60_053_413);
        assert_eq!((r.shot(), r.difficulty()), (10, 1));
        assert!(!r.practice());
        assert_eq!(r.spell_id(), -1);
        assert_eq!(r.clear_status(), 2);
        assert_eq!(r.first_stage(), Some(0));
        let scores: Vec<(usize, u32)> = r
            .stages
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|s| (i, s.score)))
            .collect();
        assert_eq!(
            scores,
            [
                (0, 3_178_823),
                (1, 10_268_371),
                (2, 19_878_604),
                (4, 30_815_476),
                (5, 41_463_988),
                (6, 60_053_413),
            ]
        );
        for (i, stage) in r.stages.iter().enumerate() {
            let Some(stage) = stage else { continue };
            assert!(!stage.inputs.is_empty(), "stage {i} inputs");
            assert!(!stage.fps.is_empty(), "stage {i} fps");
            // Stream layout: dummy word + one word per played frame + terminator + two fixed tail words.
            assert!(stage.inputs.len() >= 4, "stage {i} tail");
        }
        let mut copy = r.clone();
        let encoded = copy.encode(&mut crate::rng::Rng::seeded(1));
        let again = validate_replay(&encoded, None).unwrap();
        assert_eq!(again.name(), r.name());
        assert_eq!(again.score(), r.score());
        for (i, (orig, round)) in r.stages.iter().zip(again.stages.iter()).enumerate() {
            let Some(orig) = orig else { continue };
            let round = round.as_ref().expect("re-encoded stage present");
            assert_eq!(round.score, orig.score, "stage {i} score");
            assert_eq!(round.inputs, orig.inputs, "stage {i} inputs");
            assert_eq!(round.fps, orig.fps, "stage {i} fps");
        }
    }

    // Every bundled fixture in tools/replays parses with the replay codec and is a
    // retail 1.00d recording (`0100d` tag, 840704-byte executable, 0xA26861B9 sum).
    #[test]
    fn all_bundled_replay_fixtures_validate() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/replays");
        let version_list = format!("0100d {EXE_SIZE} {EXE_SUM}\n");
        let mut count = 0usize;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rpy") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let replay = validate_replay(&bytes, Some(version_list.as_bytes()))
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(
                &replay.info[0x12C - HEADER..0x134 - HEADER],
                b"0100d\0\0\0",
                "{}: not a retail 1.00d replay",
                path.display()
            );
            count += 1;
        }
        assert_eq!(count, 65, "expected 65 bundled retail 1.00d replay fixtures, got {count}");
    }

    // 15 §3.2: fps sample 0 is the carried fps_now (0 after boot), later samples 60; the next stage carries 60.
    #[test]
    fn fps_sample0_carried() {
        let mut g = crate::gamemanager::Game::default();
        assert_eq!(g.replay_fps, 0);
        record_added_callback(&mut g, &crate::player::Stats::default());
        let mut t = ReplayManager {
            play: false,
            stage: 0,
            cursor: 0,
            frame: 0,
            bonus_frames: 0,
            fps_q: 0,
            repeat_ctr: 0,
            debug: false,
            rng_snap: 0,
        };
        g.flags = crate::gamemanager::F_RUNNING;
        let mut input = crate::unsorted::Input::default();
        for _ in 0..61 {
            t.record_on_update(&mut g, &mut input);
        }
        let s = g.rpy.as_ref().unwrap().stages[0].as_ref().unwrap();
        assert_eq!(s.fps, [0, 60, 60, 60]);
        assert_eq!(g.replay_fps, 60);
    }
}
#[cfg(test)]
#[test]
fn dump_demos() {
    let Some(ar) = crate::core::testdata::archive() else {
        return;
    };
    let ver = ar.read(crate::scoredat::VER_LIST_NAME).ok();
    for n in 0..4 {
        let r = validate_replay(
            &ar.read(&format!("demorpy{n}.rpy")).unwrap(),
            ver.as_deref(),
        )
        .unwrap();
        let st = r.first_stage().unwrap();
        let s = r.stages[st].as_ref().unwrap();
        let mut s2 = s.clone();
        s2.inputs.truncate(8);
        s2.fps.truncate(4);
        eprintln!(
            "demo{n} shot {} diff {} stage {st} name {:?} date {:?} score {} n_in {} n_fps {} cfg {:02x?} {:?}",
            r.shot(),
            r.difficulty(),
            r.name(),
            r.date(),
            r.score(),
            s.inputs.len(),
            s.fps.len(),
            r.config(),
            s2
        );
        eprintln!("tail {:x?}", &s.inputs[s.inputs.len() - 4..]);
    }
}
