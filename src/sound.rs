#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Sound manager (13 §1, 02 §4–§5): SE queue flushed by `SoundPlayer::PlayQueuedSounds` 0x45D790 and the `Music_*` / `Bgm_*` BGM state.




// Sound effect ids (13 §1.1).
pub const PLST: i32 = 0;
pub const ENEP0: i32 = 2;
pub const ENEP1: i32 = 3;
pub const PLDEAD: i32 = 4;
pub const OK: i32 = 10;
pub const CANCEL: i32 = 11;
pub const SELECT: i32 = 12;
pub const TAN00_LOUD: i32 = 15;
pub const DAMAGE0: i32 = 20;
pub const ITEM0: i32 = 21;
pub const EXTEND: i32 = 28;
pub const TIMEOUT: i32 = 29;
pub const GRAZE: i32 = 30;
pub const POWERUP: i32 = 31;
pub const PAUSE: i32 = 34;
pub const CARDGET: i32 = 35;
pub const OPTION: i32 = 36;
pub const DAMAGE1: i32 = 37;
pub const TIMEOUT2: i32 = 38;
pub const OPSHOW: i32 = 39;
pub const OPHIDE: i32 = 40;
pub const INVALID: i32 = 41;
pub const ITEM1: i32 = 44;
// se_ok00 at −100: ECL op 181 (clock +1, 13 §1.4).
pub const OK_CLOCK: i32 = 45;

// SE table 0x4C8040 (13 §1.1): wave file, volume in 1/100 dB; the unused priority word is not kept.
pub const TABLE: [(&str, i16); 46] = [
    ("se_plst00", -1900),
    ("se_plst00", -2100),
    ("se_enep00", -1200),
    ("se_enep00", -1500),
    ("se_pldead00", -1100),
    ("se_power0", -700),
    ("se_power1", -700),
    ("se_tan00", -1900),
    ("se_tan01", -2200),
    ("se_tan02", -2400),
    ("se_ok00", -1100),
    ("se_cancel00", -1100),
    ("se_select00", -1500),
    ("se_gun00", -1500),
    ("se_cat00", -1000),
    ("se_tan00", -1100),
    ("se_lazer00", -1300),
    ("se_lazer01", -1400),
    ("se_enep01", -900),
    ("se_nep00", -400),
    ("se_damage00", -880),
    ("se_item00", -1500),
    ("se_tan00", -300),
    ("se_tan01", -1800),
    ("se_tan02", -1800),
    ("se_kira00", -1100),
    ("se_kira01", -1300),
    ("se_kira02", -1500),
    ("se_extend", -500),
    ("se_timeout", -500),
    ("se_graze", -1100),
    ("se_powerup", -800),
    ("se_graze", -1200),
    ("se_kira00", -500),
    ("se_pause", -800),
    ("se_cardget", -800),
    ("se_option", -800),
    ("se_damage01", -700),
    ("se_timeout2", -300),
    ("se_opshow", -800),
    ("se_ophide", -800),
    ("se_invalid", -200),
    ("se_slash", 0),
    ("se_slash", -600),
    ("se_item01", -800),
    ("se_ok00", -100),
];

const MAX_IDS: usize = 12;
const MAX_PANS: usize = 128;

// Per-frame queue (13 §1.2): up to 12 distinct ids (manager +0x620), each with up to 128 pan values (+0x680);
// a 13th distinct id in one frame is dropped, so each id sounds at most once per frame.
#[derive(Clone, Default, Debug)]
pub struct Queue {
    slots: Vec<(i32, Vec<i32>)>,
}

impl Queue {
    pub fn push(&mut self, id: i32, pan: i32) {
        // No range check in the original, but no caller passes an invalid id (13 §1.2); this guard is never taken.
        if id.cast_unsigned() as usize >= TABLE.len() {
            return;
        }
        if let Some((_, pans)) = self.slots.iter_mut().find(|(i, _)| *i == id) {
            if pans.len() < MAX_PANS {
                pans.push(pan);
            }
        } else if self.slots.len() < MAX_IDS {
            self.slots.push((id, vec![pan]));
        }
    }

    // SoundPlayer::PlayQueuedSounds: (id, integer average pan) in queue order; the queue is cleared.
    #[expect(
        clippy::cast_possible_wrap,
        reason = "at most MAX_PANS = 128 pans per id"
    )]
    pub fn drain(&mut self) -> Vec<(i32, i32)> {
        self.slots
            .drain(..)
            .map(|(id, p)| (id, p.iter().sum::<i32>() / p.len() as i32))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

impl Queue {
    // SoundPlayer::QueueSound(id, pan); every call site passes pan 0 (13 §1.2).
    pub fn queue_sound(&mut self, id: i32) {
        self.push(id, 0);
    }

    // SoundPlayer::QueueSoundPanned(id, x): pan = trunc((x − 192)·1000/192), −1000 at x = 0 … +1000 at x = 384 (13 §1.2).
    pub fn queue_sound_panned(&mut self, id: i32, x: f32) {
        self.push(id, ((x - 192.0) * 1000.0 / 192.0) as i32);
    }
}

// One device call of the frame, executed in order by `audio::Audio::exec`. Track
// lookup, slots, music-mode routing and the BGM fade state machine are resolved in `Bgm` before a command is made.
#[derive(Clone, Debug)]
pub enum SoundCmd {
    // SoundPlayer::PlayQueuedSounds per flushed id (13 §1.3): pan and volume in 1/100 dB.
    Se { id: usize, pan: i32, vol: i32 },
    Wav(WavCmd),
    Midi(MidiCmd),
}

// Music mode 1 streaming object (02 §3–§4).
#[derive(Clone, Debug)]
pub enum WavCmd {
    // Play command: rewind, fill the ring from the stored track and play (02 §3).
    Play(Track),
    // `CSound::Stop` 0x4728E0: stop, position 0; the object and ring stay.
    Stop,
    // `Stop` with the position kept (true: command 6, mode-1 fade end) / `Play` at the position (false: command 7).
    Pause(bool),
    // Sound manager release on restart (00 §2): the streaming object is gone.
    Release,
    // `CSound::SetVolume` 0x472840 after the BGM-volume curve (1/100 dB).
    Volume(i32),
}

// Music mode 2 MIDI object (02 §5); slot data, parsing and the open slot live in the back end.
#[derive(Clone, Debug)]
pub enum MidiCmd {
    // `MidiPlayer::LoadFile(slot, name)`.
    Load { slot: usize, name: String },
    // `MidiPlayer::Stop`, `MidiPlayer::ParseFile(slot)`, `MidiPlayer::Play`.
    PlaySlot(usize),
    // `MidiPlayer::Stop`, `MidiPlayer::Load(name)` (slot 31), `MidiPlayer::Play`.
    PlayFile(String),
    Stop,
    // init.mid reset: `MidiPlayer::Stop`, `MidiPlayer::ParseFile(30)`, `MidiPlayer::Play`.
    Reset,
    // `MidiPlayer::FadeOut(ms)`.
    Fade(u32),
}

// Streaming-object fade (02 §4): `mode` 1 `App::FadeOutMusic`, 2 `SoundPlayer::FadeInBgm`, 3 `SoundPlayer::FadeUpBgm`,
// 4 `SoundPlayer::FadeDownBgm`; `n` counts down from N = trunc(secs·60) once per Supervisor calc.
#[derive(Clone, Debug)]
pub(crate) struct Fade {
    mode: u8,
    n: i32,
    total: i32,
}

// One fade tick: a new attenuation (1/100 dB), the end (mode 0, last value stays), or stop the buffer (mode 1).
#[derive(Debug, PartialEq)]
pub(crate) enum FadeTick {
    Volume(i32),
    End,
    Stop,
}

impl Fade {
    pub(crate) fn new(mode: u8, secs: f32) -> Self {
        let total = (secs * 60.0) as i32;
        Self {
            mode,
            n: total,
            total,
        }
    }

    // `SoundPlayer::UpdateBgmFades` 0x447764: n −= 1, n < 1 ends; p is linear in dB (integer division).
    pub(crate) fn tick(&mut self) -> FadeTick {
        self.n -= 1;
        let (n, t) = (self.n, self.total);
        match self.mode {
            _ if n >= 1 => FadeTick::Volume(match self.mode {
                1 => n * 5000 / t - 5000,
                2 => -(n * 5000 / t),
                3 => -(n * 1000 / t),
                _ => n * 1000 / t - 1000,
            }),
            1 => FadeTick::Stop,
            _ => FadeTick::End,
        }
    }
}

// Effective music path: mode 2 without a usable synth falls back to the WAV track (port).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Path {
    Off,
    Wav,
    Midi,
}

// App::LoadMidi's .mid → .wav rename plus SoundPlayer::FindTrackIndex 0x45C6B0 (02 §4): basename, case-sensitive compare,
// no match → track 0 (th08_01.wav). So the std typos th08_02 / th08_13_b play the title theme.
fn find_track<'a>(tracks: &'a [Track], name: &str) -> Option<&'a Track> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let wav = match base.rfind('.') {
        Some(i) => format!("{}.wav", &base[..i]),
        None => base.to_string(),
    };
    tracks.iter().find(|t| t.name == wav).or(tracks.first())
}

// The sound manager's BGM side (02 §4–§5): music mode, BGM volume, fade, WAV slots; every device effect is pushed
// to `out` (SE flushes too, 13 §1.3) and drained by `Ctx::flush_sound` in call order.
#[derive(Clone, Debug)]
pub struct Bgm {
    // thbgm.fmt tracks (02 §2).
    tracks: Vec<Track>,
    // BGM volume cfg +0x27 (0..100) and the current fade attenuation p (1/100 dB, 0 = none), 02 §4.
    pub(crate) bgm_volume: u8,
    pub(crate) fade_p: i32,
    // Sound command 5 queued by App::FadeOutMusic (whole seconds), started by SoundPlayer::PlayQueuedSounds.
    pub(crate) fade_req: Option<i32>,
    pub(crate) fade: Option<Fade>,
    // Music slots 0..15 (02 §3 preload): the name queued by sound command 1 (`App::LoadMidi`), started by `play_slot`.
    pub(crate) slots: [Option<String>; 16],
    // Music mode cfg +0x1F (02 §4): 0 off, 1 WAV, 2 MIDI.
    music: u8,
    // Host input: the back end has a MIDI synth when a SoundFont is found — else mode 2 takes the WAV path.
    pub midi_ready: bool,
    pub out: Vec<SoundCmd>,
}

impl Default for Bgm {
    fn default() -> Self {
        Self::new(&[])
    }
}

impl Bgm {
    pub fn new(fmt: &[u8]) -> Self {
        Self {
            tracks: parse_fmt(fmt),
            bgm_volume: 100,
            fade_p: 0,
            fade_req: None,
            fade: None,
            slots: Default::default(),
            music: 1,
            midi_ready: false,
            out: Vec::new(),
        }
    }

    pub(crate) fn path(&self) -> Path {
        match self.music {
            0 => Path::Off,
            2 if self.midi_ready => Path::Midi,
            _ => Path::Wav,
        }
    }

    fn wav(&mut self, c: WavCmd) {
        self.out.push(SoundCmd::Wav(c));
    }

    fn midi(&mut self, c: MidiCmd) {
        self.out.push(SoundCmd::Midi(c));
    }

    // SoundPlayer::PlayQueuedSounds per flushed id (13 §1.3).
    pub fn play_se(&mut self, id: usize, pan: i32, vol: i32) {
        self.out.push(SoundCmd::Se { id, pan, vol });
    }

    // init.mid reset (02 §5): `MidiPlayer::Stop`, `MidiPlayer::ParseFile(30)`, `MidiPlayer::Play` in mode 2 at main-menu Quit, GameManager::DeletedCallback
    // after its App::StopMusic, the Supervisor teardown and the option BGM item's Left from mode 2 (15 §1.3).
    pub fn midi_reset(&mut self) {
        if self.path() == Path::Midi {
            self.midi(MidiCmd::Reset);
        }
    }

    // App::LoadMidi + App::PlayMidi / App::PlayMusic in one step; mode 0 plays nothing; heard flags are set by callers.
    // MIDI: `MidiPlayer::Stop`, `MidiPlayer::Load(name)` (slot 31), `MidiPlayer::Play`. WAV: loads the stored part (never past
    // loop_end) and plays; script names like "bgm/th08_00.mid" are renamed and unknown names fall back to track 0.
    pub fn play_bgm(&mut self, name: &str) {
        match self.path() {
            Path::Off => {}
            Path::Wav => self.play_wav(name),
            // MIDI calls only; a WAV buffer is not touched (02 §4/§5).
            Path::Midi => self.midi(MidiCmd::PlayFile(name.to_owned())),
        }
    }

    // WAV paths never call a MIDI function: after option Reset from mode 2 the MIDI song keeps playing (15 §1.3).
    fn play_wav(&mut self, name: &str) {
        let Some(t) = find_track(&self.tracks, name).cloned() else {
            log::warn!("no bgm {name}");
            return;
        };
        // SoundPlayer::PlayQueuedSounds play stages 0 (stop: fade mode 0) and 4 (`CSound::SetVolume(0)`); done at once here.
        (self.fade_req, self.fade, self.fade_p) = (None, None, 0);
        self.apply_volume();
        self.wav(WavCmd::Play(t));
    }

    // App::LoadMidi(slot, name) 0x447D56 (02 §4): WAV sound command 1 only prepares the slot, nothing is heard; MIDI
    // `MidiPlayer::LoadFile(slot, name)`.
    pub fn load_bgm(&mut self, slot: usize, name: &str) {
        match self.path() {
            Path::Off => {}
            Path::Wav => {
                if let Some(s) = self.slots.get_mut(slot) {
                    *s = Some(name.to_owned());
                }
            }
            Path::Midi => self.midi(MidiCmd::Load {
                slot,
                name: name.to_owned(),
            }),
        }
    }

    // App::PlayMidi 0x447E47 (02 §4): WAV command 2 starts a loaded slot; MIDI `MidiPlayer::Stop`, `MidiPlayer::ParseFile(slot)`,
    // `MidiPlayer::Play`. The music-room heard flags are set by callers.
    pub fn play_slot(&mut self, slot: usize) {
        match self.path() {
            Path::Off => {}
            Path::Wav => match self.slots.get(slot).cloned().flatten() {
                Some(name) => self.play_wav(&name),
                None => log::warn!("bgm slot {slot} not loaded"),
            },
            Path::Midi => self.midi(MidiCmd::PlaySlot(slot)),
        }
    }

    // Sound commands 6 "Pause" (`Stop`, position kept) / 7 "UnPause" (`Play` at the position, no volume write) act in
    // music mode 1 only; the MIDI song keeps playing (02 §4). The fade is not touched.
    pub fn pause_bgm(&mut self, on: bool) {
        if self.path() == Path::Wav {
            self.wav(WavCmd::Pause(on));
        }
    }

    // App::FadeOutMusic 0x4480F8 (02 §4): MIDI `MidiPlayer::FadeOut(trunc(1000·secs))` ms, no
    // game-speed division. WAV: secs / `speed` (Supervisor+0x188) when 0 < speed ≤ 1, then command 5 with trunc(secs):
    // linear in dB from 0 to −50 dB over trunc(secs)·60 frames, then stop. Music mode 0 queues nothing.
    pub fn fade_bgm(&mut self, secs: f32, speed: f32) {
        match self.path() {
            Path::Off => {}
            Path::Wav => {
                let secs = if speed != 0.0 && speed <= 1.0 {
                    secs / speed
                } else {
                    secs
                };
                self.fade_req = Some(secs as i32);
            }
            Path::Midi => {
                // trunc(1000·secs) by ftol (02 §4).
                #[expect(clippy::cast_sign_loss, reason = "float→int stays `as` (ftol)")]
                let ms = (1000.0 * secs) as u32;
                self.midi(MidiCmd::Fade(ms));
            }
        }
    }

    // SoundPlayer::PlayQueuedSounds (13 §1.3) handling command 5: mode 1, N = n = trunc(secs·60); no volume write yet.
    pub fn start_fade(&mut self) {
        if let Some(secs) = self.fade_req.take() {
            self.fade = Some(Fade::new(1, secs as f32));
        }
    }

    // `SoundPlayer::FadeInBgm` 0x406AC0 (02 §4): immediate, mode 2, volume −10000 at once (−50 dB → ≈ 0).
    pub fn start_fade_in(&mut self, secs: f32) {
        self.fade = Some(Fade::new(2, secs));
        self.set_fade_p(-10000);
    }

    // `SoundPlayer::FadeDownBgm` 0x406B40 (02 §4): mode 4, no initial write (0 → −10 dB); the music keeps playing.
    pub fn start_dip(&mut self, secs: f32) {
        self.fade = Some(Fade::new(4, secs));
    }

    // `SoundPlayer::FadeUpBgm` 0x406BB0 (02 §4): mode 3, volume −1000 first (−10 dB → ≈ 0).
    pub fn start_fade_in_from_dip(&mut self, secs: f32) {
        self.fade = Some(Fade::new(3, secs));
        self.set_fade_p(-1000);
    }

    // 0x447764, every Supervisor calc before the input poll, also while paused (02 §4): fade tick; mode 1 `Stop`s the
    // buffer at the end with its position and last volume kept, so a later UnPause resumes it near-silent.
    pub fn tick_fade(&mut self) {
        let Some(f) = &mut self.fade else { return };
        match f.tick() {
            FadeTick::Volume(p) => self.set_fade_p(p),
            FadeTick::End => self.fade = None,
            FadeTick::Stop => {
                self.fade = None;
                self.wav(WavCmd::Pause(true));
            }
        }
    }

    // `CSound::SetVolume` 0x472840: every write goes through the BGM-volume scaling (02 §4).
    fn set_fade_p(&mut self, p: i32) {
        self.fade_p = p;
        self.apply_volume();
    }

    // Music mode cfg +0x1F, and the BGM volume through the square curve of 0x472840 (02 §4) with cfg +0x27; SE
    // volumes are applied per play.
    pub fn set_volumes(&mut self, cfg: &crate::core::config::Config) {
        self.music = cfg.music;
        self.bgm_volume = cfg.bgm_volume;
        self.apply_volume();
    }

    fn apply_volume(&mut self) {
        let db = crate::core::config::bgm_volume_curve(self.fade_p, self.bgm_volume);
        self.wav(WavCmd::Volume(db));
    }

    // App::StopMusic 0x448081 (02 §4): mode 2 `MidiPlayer::Stop`; mode 1 command 3 `CSound::Stop` (buffer stopped, fade mode 0,
    // so a queued command 5 ahead of it is cancelled too); mode 0 nothing.
    pub fn stop_bgm(&mut self) {
        match self.path() {
            Path::Off => {}
            Path::Wav => {
                (self.fade_req, self.fade) = (None, None);
                self.wav(WavCmd::Stop);
            }
            Path::Midi => self.midi(MidiCmd::Stop),
        }
    }

    // Sound manager release on restart (00 §2): the streaming object is gone; nothing is left to UnPause.
    pub fn release_bgm(&mut self) {
        self.wav(WavCmd::Release);
    }
}

// Test / tool text of a recorded `SoundCmd` stream: one "calc-frame command" line per executed command.
pub fn format_log(log: &[(u64, SoundCmd)]) -> String {
    log.iter().map(|(f, c)| format!("{f} {c:?}\n")).collect()
}

// thbgm.fmt track table and the thbgm.dat header probe (02 §1, §2).

use crate::file::{Reader, u32_at};

// thbgm.fmt record (0x34 bytes); positions are in stereo frames (bytes / 4).
#[derive(Clone, Debug)]
pub struct Track {
    pub name: String,
    pub offset: u64,
    pub loop_start: usize,
    // Loop end +0x1C = frames stored in thbgm.dat; +0x14 (full length) is larger and never read.
    pub length: usize,
}

// thbgm.dat magic "ZWAV" as a little-endian u32.
const ZWAV: u32 = u32::from_le_bytes(*b"ZWAV");

// 52-byte records up to the one whose name starts with NUL.
pub fn parse_fmt(data: &[u8]) -> Vec<Track> {
    data.as_chunks::<52>()
        .0
        .iter()
        .take_while(|e| e[0] != 0)
        .map(|e| {
            let u = |o: usize| u32_at(e, o);
            Track {
                name: String::from_utf8_lossy(&e[..16])
                    .trim_end_matches('\0')
                    .to_string(),
                offset: u64::from(u(0x10)),
                loop_start: u(0x18) as usize / 4,
                length: u(0x1c) as usize / 4,
            }
        })
        .collect()
}

// thbgm.dat header probe made by `App::LoadConfig`: "ZWAV", version 1, 0x800.
pub fn bgm_header_valid(h: &[u8]) -> bool {
    let mut r = Reader::new(h);
    r.u32() == Ok(ZWAV) && r.u32() == Ok(1) && r.u32() == Ok(0x800)
}

#[cfg(test)]
mod thbgm_tests {
    use super::*;

    #[test]
    fn fmt_records() {
        let mut d = vec![0u8; 52 * 2];
        d[..11].copy_from_slice(b"th08_01.wav");
        d[0x10] = 0x10;
        d[0x18] = 8;
        d[0x1c] = 0x40;
        let t = parse_fmt(&d);
        assert_eq!(t.len(), 1);
        assert_eq!(
            (
                t[0].name.as_str(),
                t[0].offset,
                t[0].loop_start,
                t[0].length
            ),
            ("th08_01.wav", 16, 2, 16)
        );
        let mut h = b"ZWAV".to_vec();
        h.extend(1u32.to_le_bytes());
        h.extend(0x800u32.to_le_bytes());
        assert!(bgm_header_valid(&h));
        assert!(!bgm_header_valid(&h[..8]));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_dedup_and_pan() {
        let mut q = Queue::default();
        q.push(30, 100);
        q.push(30, -300);
        q.push(2, 0);
        for id in 3..20 {
            q.push(id, 0);
        }
        q.push(30, 0);
        q.push(99, 0);
        let d = q.drain();
        assert_eq!(d.len(), 12);
        assert_eq!(d[0], (30, (100 - 300) / 3));
        assert_eq!(d[1], (2, 0));
        assert_eq!(d[11].0, 12);
        assert!(q.is_empty());
        for _ in 0..200 {
            q.push(5, 1000);
        }
        q.push(5, -1000);
        assert_eq!(q.drain(), vec![(5, 1000)]);
    }

    #[test]
    fn pan_from_x() {
        let mut q = Queue::default();
        q.queue_sound_panned(4, 384.0);
        q.queue_sound_panned(5, 0.0);
        q.queue_sound_panned(6, 192.0);
        assert_eq!(q.drain(), vec![(4, 1000), (5, -1000), (6, 0)]);
    }

    #[test]
    fn music_off_plays_nothing() {
        // cfg +0x1F = 0 (02 §4): no slot is loaded and no fade is queued; mode 1 loads.
        let mut a = Bgm::default();
        let mut cfg = crate::core::config::Config {
            music: 0,
            ..crate::core::config::Config::default()
        };
        a.set_volumes(&cfg);
        a.load_bgm(0, "bgm/th08_00.mid");
        a.fade_bgm(4.0, 1.0);
        assert!(a.slots[0].is_none() && a.fade_req.is_none());
        cfg.music = 1;
        a.set_volumes(&cfg);
        a.load_bgm(0, "bgm/th08_00.mid");
        a.fade_bgm(4.0, 1.0);
        assert!(a.slots[0].is_some() && a.fade_req == Some(4));
    }

    // 02 §4: WAV fades divide by a game speed in (0, 1]; MIDI mode without a SoundFont takes the WAV path.
    #[test]
    fn wav_fade_speed_and_midi_fallback() {
        let mut a = Bgm::default();
        a.fade_bgm(4.0, 0.5);
        assert_eq!(a.fade_req, Some(8));
        a.fade_bgm(4.0, 2.0);
        assert_eq!(a.fade_req, Some(4));
        let cfg = crate::core::config::Config {
            music: 2,
            ..crate::core::config::Config::default()
        };
        a.set_volumes(&cfg);
        a.out.clear();
        a.load_bgm(0, "bgm/th08_00.mid");
        assert!(a.slots[0].is_some() && a.out.is_empty());
    }

    #[test]
    fn fade_linear_in_db() {
        // App::FadeOutMusic(4): N = 240; first tick n = 239, middle n = 120, last audible n = 1, then stop.
        let mut f = Fade::new(1, 4.0);
        let p = ticks(&mut f);
        assert_eq!(p.len(), 239);
        assert_eq!([p[0], p[119], p[238]], [-21, -2500, -4980]);
        let bgm = |p, v| crate::core::config::bgm_volume_curve(p, v);
        assert_eq!(
            [bgm(p[0], 100), bgm(p[119], 100), bgm(p[238], 100)],
            [-21, -2500, -4980]
        );
        // v = 50 (k = 0.75): trunc((p + 5000)·0.75) − 5000.
        assert_eq!(
            [bgm(p[0], 50), bgm(p[119], 50), bgm(p[238], 50)],
            [-1266, -3125, -4985]
        );
        assert_eq!(Fade::new(1, 0.0).tick(), FadeTick::Stop);
    }

    fn ticks(f: &mut Fade) -> Vec<i32> {
        std::iter::from_fn(|| match f.tick() {
            FadeTick::Volume(p) => Some(p),
            _ => None,
        })
        .collect()
    }

    // 02 §4 modes 2/3/4: last values −41 (N 120), −16 and −984 (N 60), then mode 0 with no write.
    #[test]
    fn fade_in_and_dip() {
        let mut f = Fade::new(2, 2.0);
        let p = ticks(&mut f);
        assert_eq!((p.len(), p[0], p[118]), (119, -4958, -41));
        assert_eq!(f.tick(), FadeTick::End);
        let p = ticks(&mut Fade::new(3, 1.0));
        assert_eq!((p.len(), p[0], p[58]), (59, -983, -16));
        let p = ticks(&mut Fade::new(4, 1.0));
        assert_eq!((p.len(), p[0], p[58]), (59, -17, -984));

        let mut a = Bgm::default();
        a.start_fade_in(2.0);
        assert_eq!(a.fade_p, -10000);
        (0..119).for_each(|_| a.tick_fade());
        assert_eq!(a.fade_p, -41);
        a.tick_fade();
        assert!(a.fade.is_none() && a.fade_p == -41);
        a.start_dip(1.0);
        assert_eq!(a.fade_p, -41);
        a.tick_fade();
        assert_eq!(a.fade_p, -17);
        a.start_fade_in_from_dip(1.0);
        assert_eq!(a.fade_p, -1000);
        // Every attenuation write is one Volume command; the mode-2 end writes nothing.
        let vols = a
            .out
            .iter()
            .filter(|c| matches!(c, SoundCmd::Wav(WavCmd::Volume(_))))
            .count();
        assert_eq!((vols, a.out.len()), (1 + 119 + 1 + 1, 122));
    }

    // Bgm side of audio.rs `midi_mode_calls` (02 §5): the MIDI path fills no WAV slot and queues no WAV fade.
    #[test]
    fn midi_mode_bgm_side() {
        let mut b = Bgm {
            midi_ready: true,
            ..Bgm::default()
        };
        let cfg = crate::core::config::Config {
            music: 2,
            ..crate::core::config::Config::default()
        };

        b.set_volumes(&cfg);
        b.load_bgm(1, "bgm/th08_03.mid");
        assert!(b.slots[1].is_none());
        b.out.clear();
        b.fade_bgm(3.0, 0.5);
        assert!(b.fade_req.is_none());
        assert!(matches!(b.out[..], [SoundCmd::Midi(MidiCmd::Fade(3000))]));
    }

    // Bgm side of audio.rs `wav_pause_and_fade` (02 §4): command 6 keeps the fade ticking to its end; App::StopMusic
    // clears a running fade and a queued one.
    #[test]
    fn wav_pause_bgm_side() {
        let mut b = Bgm::default();
        b.fade_bgm(4.0, 1.0);
        b.start_fade();
        b.pause_bgm(true);
        (0..240).for_each(|_| b.tick_fade());
        assert!(b.fade.is_none() && b.fade_p == -4980);
        b.pause_bgm(false);
        b.fade_bgm(4.0, 1.0);
        b.start_fade();
        b.stop_bgm();
        assert!(b.fade.is_none());
        b.fade_bgm(4.0, 1.0);
        b.stop_bgm();
        assert!(b.fade_req.is_none());
    }
}
