//! Core content views: logic reads game data only through `LogicView`, presentation-only data through `PresentView`.

use crate::core::assets::Source;
use crate::formats::archive::{Archive, Result};

// A game folder supplies the original Japanese archive.
pub const CONTENT_FILES: [&str; 1] = ["th08.dat"];

// Whether `names` hold game content (th08.dat, any letter case).
pub fn has_content<S: AsRef<str>>(names: &[S]) -> bool {
    names
        .iter()
        .any(|n| CONTENT_FILES.iter().any(|c| n.as_ref().eq_ignore_ascii_case(c)))
}

// The loaded th08.dat archive.
pub struct Content {
    archive: Archive,
}

impl Content {
    pub async fn load(source: &Source) -> anyhow::Result<Self> {
        Ok(Self {
            archive: Archive::from_bytes(source.read("th08.dat").await?)?,
        })
    }

    fn read(&self, name: &str) -> Result<Vec<u8>> {
        self.archive.read(name)
    }

    fn names(&self) -> &[String] {
        self.archive.names()
    }
}

impl From<Archive> for Content {
    fn from(archive: Archive) -> Self {
        Self { archive }
    }
}

// Every logic-relevant content read (.ecl, .std, .sht, .anm, msg, .rpy, .ver, .fmt …).
pub struct LogicView {
    content: Content,
}

impl LogicView {
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
        }
    }

    // Lookup by bare name, case-insensitive.
    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        self.content.read(name)
    }

    // The presentation layers over the same content.
    pub fn present(&self) -> PresentView<'_> {
        PresentView {
            content: &self.content,
        }
    }
}

// Presentation-only reads (jpg surfaces, se_*.wav, .mid, THTX pixels).
#[derive(Clone, Copy)]
pub struct PresentView<'a> {
    content: &'a Content,
}

impl PresentView<'_> {
    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        self.content.read(name)
    }

    pub fn names(&self) -> &[String] {
        self.content.names()
    }

    // A standalone .jpg / .png file of the archive.
    pub fn image(&self, name: &str) -> anyhow::Result<Vec<u8>> {
        Ok(self.read(name)?)
    }
}

// Config_Load's thbgm.dat header probe: the 16 header bytes, or None when the file is missing.
pub async fn bgm_header(source: &Source) -> Option<Vec<u8>> {
    source.read_range("thbgm.dat", 0, 16).await.ok()
}
