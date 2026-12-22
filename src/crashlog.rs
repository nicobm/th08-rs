//! Failure reports for players: `th08.log` (warnings and up) and `last_error.txt` from panics and start-up errors.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

const LAST_ERROR: &str = "last_error.txt";
const LOG_FILE: &str = "th08.log";
// The log stops growing here; the run's first warnings are the useful ones.
const LOG_MAX: u64 = 256 * 1024;
// Warnings kept in memory and copied into `last_error.txt`.
const TAIL: usize = 30;

#[derive(Default)]
struct State {
    dir: Option<std::path::PathBuf>,
    file: Option<std::fs::File>,
    written: u64,
    tail: VecDeque<String>,
    #[cfg(test)]
    panic_owner: Option<std::thread::ThreadId>,
}

static STATE: Mutex<State> = Mutex::new(State {
    dir: None,
    file: None,
    written: 0,
    tail: VecDeque::new(),
    #[cfg(test)]
    panic_owner: None,
});

// Nothing panics while the lock is held (lines are formatted before), so a poisoned lock is still consistent.
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

// A logger that also keeps warnings and errors: in `th08.log` and in the tail for `last_error.txt`.
pub struct Tee {
    inner: Box<dyn log::Log>,
}

impl Tee {
    // Installs `inner` (which filters itself) behind the tee; warnings and up always pass.
    pub fn install(inner: Box<dyn log::Log>, inner_max: log::LevelFilter) {
        if log::set_boxed_logger(Box::new(Tee { inner })).is_ok() {
            log::set_max_level(inner_max.max(log::LevelFilter::Warn));
        }
    }
}

// The `pulseaudio` crate's reactor logs its orderly socket close as an error (`ClientError::Disconnected`).
// The port drains the stream before teardown; real server loss during play is still reported by the audio
// thread's write error and stream-lost warnings, so only this expected shutdown record is filtered.
fn pulseaudio_shutdown_record(r: &log::Record<'_>) -> bool {
    r.level() == log::Level::Error
        && r.target() == "pulseaudio::client::reactor"
        && r.args().to_string() == "Reactor error: Client disconnected"
}

impl log::Log for Tee {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Warn || self.inner.enabled(m)
    }

    fn log(&self, r: &log::Record<'_>) {
        if pulseaudio_shutdown_record(r) {
            return;
        }
        if self.inner.enabled(r.metadata()) {
            self.inner.log(r);
        }
        if r.level() <= log::Level::Warn {
            record(&format!(
                "{} {} {}: {}",
                now(),
                r.level(),
                r.target(),
                r.args()
            ));
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

fn record(line: &str) {
    let mut s = state();
    if s.tail.len() == TAIL {
        s.tail.pop_front();
    }
    s.tail.push_back(line.to_owned());
    if s.written < LOG_MAX {
        use std::io::Write;
        let n = line.len() as u64 + 1;
        if let Some(f) = s.file.as_mut()
            && writeln!(f, "{line}").is_ok()
        {
            s.written += n;
        }
    }
}

// The config folder for `th08.log` and `last_error.txt`; the log starts empty for this run.
pub fn set_dir(dir: Option<&std::path::Path>) {
    let file = dir.and_then(|d| {
        std::fs::create_dir_all(d).ok()?;
        std::fs::File::create(d.join(LOG_FILE)).ok()
    });
    let mut s = state();
    s.dir = dir.map(std::path::Path::to_path_buf);
    s.file = file;
    s.written = 0;
}

// Panics write `last_error.txt` (with a backtrace), then run the previous hook.
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        #[cfg(test)]
        let mine = state().panic_owner == Some(std::thread::current().id());
        #[cfg(not(test))]
        let mine = true;
        if mine {
            report("panic", &info.to_string(), Some(&bt.to_string()));
        }
        prev(info);
    }));
}

// The report text: time, version, what failed, the backtrace and the last warnings.
fn report_text(kind: &str, msg: &str, backtrace: Option<&str>, tail: &[String]) -> String {
    let mut t = format!(
        "th08 last error\ntime: {}\nversion: {}\nplatform: {}-{}\n\n{kind}:\n{msg}\n",
        now(),
        crate::startup::version_line(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    if let Some(bt) = backtrace.filter(|b| !b.trim().is_empty()) {
        t.push_str("\nbacktrace:\n");
        t.push_str(bt);
        t.push('\n');
    }
    if !tail.is_empty() {
        t.push_str("\nlast warnings:\n");
        for l in tail {
            t.push_str(l);
            t.push('\n');
        }
    }
    t
}

// Writes `last_error.txt`; returns the file written.
pub fn report(kind: &str, msg: &str, backtrace: Option<&str>) -> Option<std::path::PathBuf> {
    let tail: Vec<String> = state().tail.iter().cloned().collect();
    let text = report_text(kind, msg, backtrace, &tail);
    let dir = state().dir.clone()?;
    let path = dir.join(LAST_ERROR);
    match crate::platform::write_atomic(&path, text.as_bytes()) {
        Ok(()) => Some(path),
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            None
        }
    }
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_text_sections() {
        let t = report_text(
            "start-up failure",
            "th08.dat: not found\nsecond line",
            Some("  0: main"),
            &["w1".into()],
        );
        assert!(
            t.contains("version: ") && t.contains("backtrace:\n  0: main") && t.ends_with("w1\n")
        );
        let t = report_text("panic", "boom", None, &[]);
        assert!(!t.contains("backtrace") && !t.contains("last warnings"));
    }

    // Only the PulseAudio reactor's orderly-close record is filtered; real errors pass.
    #[test]
    fn pulseaudio_shutdown_record_is_filtered() {
        fn filtered(level: log::Level, target: &str, msg: &str) -> bool {
            let args = format_args!("{msg}");
            let rec = log::Record::builder()
                .args(args)
                .level(level)
                .target(target)
                .build();
            pulseaudio_shutdown_record(&rec)
        }
        assert!(filtered(
            log::Level::Error,
            "pulseaudio::client::reactor",
            "Reactor error: Client disconnected"
        ));
        assert!(!filtered(
            log::Level::Error,
            "pulseaudio::client::reactor",
            "Reactor error: I/O error"
        ));
        assert!(!filtered(
            log::Level::Error,
            "th08::audio::audio",
            "Reactor error: Client disconnected"
        ));
    }

    #[test]
    fn log_file_and_report() {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                state().panic_owner = None;
                set_dir(None);
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "th08-crashlog-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _guard = Guard;
        state().panic_owner = Some(std::thread::current().id());
        set_dir(Some(&dir));
        record("2026 WARN x: first");
        let path = report("start-up failure", "no adapter", None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("no adapter") && text.contains("first"));
        assert!(
            std::fs::read_to_string(dir.join(LOG_FILE))
                .unwrap()
                .contains("first")
        );
        install_panic_hook();
        assert!(std::panic::catch_unwind(|| panic!("boom")).is_err());
        drop(std::panic::take_hook());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("panic:\n") && text.contains("boom") && text.contains("backtrace:"));
        drop(_guard);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
