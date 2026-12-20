//! Single-instance guard (GameWindow::CheckForRunningGameInstance 0x443840): the Windows
//! build holds the session-wide named mutex "Touhou 08 App" and reports
//! `二つは起動できません` when it already exists. On Linux the same guard is an advisory file
//! lock in `$XDG_RUNTIME_DIR`, held for the lifetime of the process.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

const LOCK_FILE: &str = "th08-rs.lock";
// TH_ERR_ALREADY_RUNNING (config/i18n.csv).
pub const ALREADY_RUNNING: &str = "二つは起動できません";

pub struct SingleInstance {
    // Dropping the file releases the lock.
    _file: File,
}

#[derive(Debug)]
pub enum LockError {
    AlreadyRunning,
    Io(io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str(ALREADY_RUNNING),
            Self::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for LockError {}

// The per-session runtime directory (directories::BaseDirs validates XDG_RUNTIME_DIR as an
// absolute path); fall back to the temp directory when a session does not provide one.
fn lock_dir() -> PathBuf {
    directories::BaseDirs::new()
        .and_then(|b| b.runtime_dir().map(Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir)
}

impl SingleInstance {
    pub fn acquire() -> Result<Self, LockError> {
        Self::acquire_at(&lock_dir())
    }

    pub fn acquire_at(dir: &Path) -> Result<Self, LockError> {
        std::fs::create_dir_all(dir).map_err(LockError::Io)?;
        let path = dir.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(LockError::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(std::fs::TryLockError::WouldBlock) => Err(LockError::AlreadyRunning),
            Err(std::fs::TryLockError::Error(e)) => Err(LockError::Io(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_instance_is_rejected_and_released_on_drop() {
        let dir = std::env::temp_dir().join(format!(
            "th08-instance-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let first = SingleInstance::acquire_at(&dir).expect("first instance");
        assert!(matches!(
            SingleInstance::acquire_at(&dir),
            Err(LockError::AlreadyRunning)
        ));
        drop(first);
        let again = SingleInstance::acquire_at(&dir).expect("released after drop");
        drop(again);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
