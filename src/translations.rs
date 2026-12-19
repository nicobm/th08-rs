//! Translation packs from the settings screens: server language list, download / update / remove jobs, progress.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::thcrap::Progress;
use crate::thcrap::manage::{self, ServerLang};
use crate::thcrap::{thcrap::Vanilla, thpatch::Client};

// Where the importer reads the vanilla text (it maps the translation's keys through th08.dat / th08.pak).
pub enum Data {
    Dir(PathBuf),
    Bytes {
        name: String,
        bytes: Vec<u8>,
    },
}

impl Data {
    fn vanilla(self) -> anyhow::Result<Vanilla> {
        match self {
            Data::Dir(d) => Vanilla::from_game_dir(&d),
            Data::Bytes { name, bytes } => Vanilla::from_bytes(&name, bytes),
        }
    }
}

// The outcome of the last job, for the screen to word.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Installed { lang: String, percent: f64 },
    Removed { lang: String },
    Failed { lang: String, error: String },
}

#[derive(Clone, Debug, Default)]
pub struct State {
    // The running job: a language code, or "" for the list.
    pub busy: Option<String>,
    // Files of the running download done / total; `building` once the download is over.
    pub files: (usize, usize),
    pub building: bool,
    pub last_line: String,
    pub server: Option<Vec<ServerLang>>,
    pub outcome: Option<Outcome>,
    // Bumped whenever the installed packs change.
    pub generation: u64,
}

// The state is plain data, so a panic in a job leaves it usable.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

// A panic payload as text.
fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into())
}

type Repaint = Arc<dyn Fn() + Send + Sync>;

pub struct Manager {
    config: PathBuf,
    state: Arc<Mutex<State>>,
    repaint: Repaint,
}

struct Report {
    state: Arc<Mutex<State>>,
    repaint: Repaint,
}

impl Report {
    fn finish_list(&self, result: anyhow::Result<Vec<ServerLang>>) -> Option<Outcome> {
        match result {
            Ok(list) => {
                let mut state = lock(&self.state);
                state.server = Some(list);
                if matches!(&state.outcome, Some(Outcome::Failed { lang, .. }) if lang == "thpatch.net")
                {
                    state.outcome = None;
                }
                None
            }
            Err(e) => Some(Outcome::Failed {
                lang: "thpatch.net".into(),
                error: format!("{e:#}"),
            }),
        }
    }
}

impl Progress for Report {
    fn line(&self, s: &str) {
        log::info!("translations: {s}");
        s.trim().clone_into(&mut lock(&self.state).last_line);
        (self.repaint)();
    }

    fn files(&self, done: usize, total: usize) {
        lock(&self.state).files = (done, total);
        (self.repaint)();
    }
}

impl Manager {
    // `config` = the config folder (packs go to `<config>/packs`); `repaint` wakes the screen after a change.
    pub fn new(config: &Path, repaint: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            config: config.to_path_buf(),
            state: Arc::default(),
            repaint: Arc::new(repaint),
        }
    }

    pub fn config(&self) -> &Path {
        &self.config
    }

    pub fn packs_dir(&self) -> PathBuf {
        manage::packs_dir(&self.config)
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    pub fn busy(&self) -> bool {
        lock(&self.state).busy.is_some()
    }

    fn report(&self) -> Report {
        Report {
            state: self.state.clone(),
            repaint: self.repaint.clone(),
        }
    }
}

impl Manager {
    // Runs `job` on a new thread unless one is running; false = refused.
    fn spawn(
        &self,
        what: &str,
        job: impl FnOnce(&Report) -> Option<Outcome> + Send + 'static,
    ) -> bool {
        {
            let mut s = lock(&self.state);
            if s.busy.is_some() {
                return false;
            }
            s.busy = Some(what.to_string());
            s.files = (0, 0);
            s.building = false;
            s.last_line.clear();
        }
        let r = self.report();
        let what = what.to_string();
        std::thread::spawn(move || {
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&r)))
                .unwrap_or_else(|p| {
                    let error = format!("internal error: {}", panic_text(&*p));
                    log::error!("translations: job {what:?} {error}");
                    lock(&r.state).generation += 1;
                    Some(Outcome::Failed {
                        lang: if what.is_empty() {
                            "thpatch.net".into()
                        } else {
                            what
                        },
                        error,
                    })
                });
            let mut s = lock(&r.state);
            if out.is_some() {
                s.outcome = out;
            }
            s.busy = None;
            drop(s);
            (r.repaint)();
        });
        true
    }

    pub fn load_list(&self) -> bool {
        self.load_list_with(|| manage::server_languages(&Client::new()))
    }

    fn load_list_with(
        &self,
        read: impl FnOnce() -> anyhow::Result<Vec<ServerLang>> + Send + 'static,
    ) -> bool {
        self.spawn("", |r| r.finish_list(read()))
    }

    // Download (or update) `code` into `<config>/packs/lang_<code>`.
    pub fn install(&self, code: &str, data: Data) -> bool {
        let code = code.to_string();
        let config = self.config.clone();
        self.spawn(&code.clone(), move |r| {
            let res = data.vanilla().and_then(|v| {
                let built = Building(r);
                manage::install(&Client::new(), &code, &v, &config, &built)
            });
            let mut s = lock(&r.state);
            s.generation += 1;
            Some(match res {
                Ok(sum) => Outcome::Installed {
                    lang: code,
                    percent: sum.percent,
                },
                Err(e) => Outcome::Failed {
                    lang: code,
                    error: format!("{e:#}"),
                },
            })
        })
    }

    pub fn remove(&self, code: &str) -> bool {
        let code = code.to_string();
        let config = self.config.clone();
        self.spawn(&code.clone(), move |r| {
            let res = manage::remove(&code, &config);
            lock(&r.state).generation += 1;
            Some(match res {
                Ok(()) => Outcome::Removed { lang: code },
                Err(e) => Outcome::Failed {
                    lang: code,
                    error: format!("{e:#}"),
                },
            })
        })
    }
}

// Progress that marks the build step once the download reports its last file.
struct Building<'a>(&'a Report);

impl Progress for Building<'_> {
    fn line(&self, s: &str) {
        self.0.line(s);
    }

    fn files(&self, done: usize, total: usize) {
        self.0.files(done, total);
        lock(&self.0.state).building = done == total;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn wait(m: &Manager) -> State {
        let t = std::time::Instant::now();
        while m.busy() {
            assert!(t.elapsed().as_secs() < 10, "job still busy");
            std::thread::yield_now();
        }
        m.state()
    }

    // A panicking job ends as failed, not busy, and the next job is accepted.
    #[test]
    fn panicking_job_fails() {
        let m = Manager::new(Path::new("/nonexistent"), || {});
        assert!(m.spawn("xx", |r| {
            let _g = r.state.lock();
            panic!("boom")
        }));
        let s = wait(&m);
        assert!(m.state.is_poisoned());
        assert_eq!(
            s.outcome,
            Some(Outcome::Failed {
                lang: "xx".into(),
                error: "internal error: boom".into()
            })
        );
        assert!(m.spawn("", |_| panic!("{}", 1)));
        assert!(
            matches!(wait(&m).outcome, Some(Outcome::Failed { lang, error })
            if lang == "thpatch.net" && error == "internal error: 1")
        );
    }

    #[test]
    fn list_failure_keeps_snapshot_and_allows_retry() {
        let m = Manager::new(Path::new("/nonexistent"), || {});
        let fail = || anyhow::bail!("language lang_two: read files.js: connection reset");
        let snapshot = |revision: &str| {
            ["lang_one", "lang_two"]
                .into_iter()
                .map(|id| ServerLang {
                    id: id.into(),
                    title: id.into(),
                    base: Vec::new(),
                    text_files: 1,
                    chain_files: 1,
                    images: 0,
                    revision: revision.into(),
                })
                .collect::<Vec<_>>()
        };

        assert!(m.load_list_with(fail));
        wait(&m);
        let failed = m.state();
        assert!(failed.server.is_none());
        assert!(matches!(
            failed.outcome,
            Some(Outcome::Failed { ref lang, .. }) if lang == "thpatch.net"
        ));

        assert!(m.load_list_with(move || Ok(snapshot("first"))));
        wait(&m);
        let first = m.state();
        assert_eq!(first.outcome, None);
        let server = first.server.clone().unwrap();
        assert_eq!(server.len(), 2);
        assert_eq!(server[0].code(), "one");
        assert_eq!(server[1].code(), "two");

        assert!(m.load_list_with(fail));
        wait(&m);
        let failed_refresh = m.state();
        assert_eq!(failed_refresh.server, first.server);
        assert_eq!(failed_refresh.outcome, failed.outcome);

        assert!(m.load_list_with(move || Ok(snapshot("second"))));
        wait(&m);
        let refreshed = m.state();
        assert_eq!(refreshed.outcome, None);
        let server = refreshed.server.unwrap();
        assert_eq!(server.len(), 2);
        assert_eq!(server[0].revision, "second");
        assert_eq!(server[1].revision, "second");
    }

    #[test]
    fn installed_packs_are_listed() {
        let d = std::env::temp_dir().join(format!("th08-packs-{}", std::process::id()));
        std::fs::create_dir_all(d.join("packs/lang_xx")).unwrap();
        std::fs::write(
            d.join("packs/lang_xx/pack.toml"),
            "id = \"lang_xx\"\nlanguage = \"xx\"\ntitle = \"X\"\ncoverage = 50.0\n",
        )
        .unwrap();
        let packs = crate::packs::installed(None, Some(&d));
        assert_eq!(packs[0].language, "xx");
        assert!(packs[0].managed);
        assert_eq!(packs[0].coverage, Some(50.0));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
