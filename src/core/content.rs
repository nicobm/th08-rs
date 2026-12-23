//! Core content views: logic reads game data only through `LogicView`, presentation-only data through `PresentView`.

use crate::core::assets::Source;
use crate::archive::{DatArchive, Result};

// The loaded th08.dat archive.
pub struct Content {
    archive: DatArchive,
}

impl Content {
    pub async fn load(source: &Source) -> anyhow::Result<Self> {
        Ok(Self {
            archive: DatArchive::from_bytes(source.read("th08.dat").await?)?,
        })
    }

    fn read(&self, name: &str) -> Result<Vec<u8>> {
        self.archive.read(name)
    }

    fn names(&self) -> &[String] {
        self.archive.names()
    }
}

impl From<DatArchive> for Content {
    fn from(archive: DatArchive) -> Self {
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

// App::LoadConfig's thbgm.dat header probe: the 16 header bytes, or None when the file is missing.
pub async fn bgm_header(source: &Source) -> Option<Vec<u8>> {
    source.read_range("thbgm.dat", 0, 16).await.ok()
}
