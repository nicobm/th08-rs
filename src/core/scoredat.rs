//! score.dat boot-loaded version list for ExeCheck and the port's save storage (15 §2).

pub use crate::formats::scoredat::*;

// Supervisor+0x360 / +0x35C: the version list buffer (§2.10), kept for the whole run (Supervisor_OnRegister
// 0x4461A0; the archive copy is the same for every caller); unset → ExeCheck step 1 (pass).
#[derive(Clone, Debug, Default)]
pub struct VerList(Option<Vec<u8>>);

impl VerList {
    // Supervisor_OnRegister 0x4461A0: set once at boot.
    pub fn set(&mut self, list: Vec<u8>) {
        if self.0.is_none() {
            self.0 = Some(list);
        }
    }

    pub fn get(&self) -> Option<&[u8]> {
        self.0.as_deref()
    }

    // ScoreDat_Load chunk walk (§2.1) with the boot-loaded version list.
    pub fn parse(&self, file: &[u8]) -> Result<ScoreDat> {
        ScoreDat::parse(file, self.get())
    }
}
