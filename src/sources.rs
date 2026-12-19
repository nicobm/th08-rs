//! Concrete game data source (local game directory) implementing `assets::DataSource`.

use anyhow::Result;
use crate::core::assets::{BoxFuture, DataSource, Source};

// Game directory as a `Source`.
pub fn native(dir: std::path::PathBuf) -> Source {
    Source::new(DirSource(dir))
}

// Loose files in one directory.
pub struct DirSource(pub std::path::PathBuf);

impl DataSource for DirSource {
    fn names(&self) -> Vec<String> {
        std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn fetch<'a>(
        &'a self,
        name: &'a str,
        range: Option<(u64, usize)>,
    ) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            use anyhow::Context as _;
            use std::io::{Read, Seek, SeekFrom};
            let path = find_file(&self.0, name);
            let read = || -> std::io::Result<Vec<u8>> {
                Ok(match range {
                    None => std::fs::read(&path)?,
                    Some((off, len)) => {
                        let mut f = std::fs::File::open(&path)?;
                        f.seek(SeekFrom::Start(off))?;
                        let mut buf = vec![0; len];
                        f.read_exact(&mut buf)?;
                        buf
                    }
                })
            };
            read().with_context(|| path.display().to_string())
        })
    }
}

// Game file lookup: exact name first, else a case-insensitive match in `dir`;
// a missing file gives `dir/name` so the read error names it.
pub fn find_file(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let exact = dir.join(name);
    if exact.exists() {
        return exact;
    }
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map_or(exact, |e| e.path())
}
