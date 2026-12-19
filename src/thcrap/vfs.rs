//! File access of the importer on the local file system.

use std::io;
use std::path::{Path, PathBuf};

pub use std::fs::{create_dir_all, read, read_to_string, remove_dir_all, rename, write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Other,
}

// What `p` is, without following a symlink (a symlink is `Other`); None = nothing there.
pub fn kind(p: &Path) -> Option<Kind> {
    let t = std::fs::symlink_metadata(p).ok()?.file_type();
    Some(if t.is_dir() {
        Kind::Dir
    } else if t.is_file() {
        Kind::File
    } else {
        Kind::Other
    })
}

pub fn len(p: &Path) -> Option<u64> {
    std::fs::metadata(p).ok().map(|m| m.len())
}

// The entries of a folder, unsorted.
pub fn list(p: &Path) -> io::Result<Vec<PathBuf>> {
    std::fs::read_dir(p)?.map(|e| e.map(|e| e.path())).collect()
}

pub fn modified(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn exists(p: &Path) -> bool {
    kind(p).is_some()
}

pub fn is_file(p: &Path) -> bool {
    kind(p) == Some(Kind::File)
}

pub fn is_dir(p: &Path) -> bool {
    kind(p) == Some(Kind::Dir)
}

// Every file under `dir` as (path relative to it with '/', bytes), in name order.
pub fn files_under(dir: &Path) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for p in list(&d)? {
            match kind(&p) {
                Some(Kind::Dir) => stack.push(p),
                Some(Kind::File) => {
                    let rel = p
                        .strip_prefix(dir)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((rel, read(&p)?));
                }
                _ => {}
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_under_walks_folders() {
        let d = std::env::temp_dir().join(format!("th08-vfs-{}", std::process::id()));
        write_tree(&d);
        let f = files_under(&d).unwrap();
        let names: Vec<&str> = f.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(names, ["a.txt", "sub/b.txt"]);
        assert!(is_dir(&d) && is_file(&d.join("a.txt")) && !exists(&d.join("x")));
        assert_eq!(len(&d.join("sub/b.txt")), Some(1));
        remove_dir_all(&d).unwrap();
    }

    fn write_tree(d: &Path) {
        create_dir_all(d.join("sub")).unwrap();
        write(d.join("a.txt"), b"ab").unwrap();
        write(d.join("sub/b.txt"), b"c").unwrap();
    }
}
