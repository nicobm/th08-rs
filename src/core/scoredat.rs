//! score.dat boot-loaded version list for ExeCheck and the port's save storage (15 §2).

pub use crate::formats::scoredat::*;

// StartupThread score backup (15 §2 / 04 file index): rotate backup/score_1..5.<yymmdd>.bak and save the
// current score.dat as score_1.YYMMDD.bak. The original only checks six-character dates with the same wildcard.
pub fn backup_score(host: &mut dyn crate::core::host::Host, score: &[u8]) {
    host.mkdir("backup");
    let matches = |name: &str, slot: i32| {
        let prefix = format!("backup/score_{slot}.");
        name.starts_with(&prefix)
            && name.ends_with(".bak")
            && name.len() == prefix.len() + 10
    };
    for name in host.list("backup/score_5.") {
        if matches(&name, 5) {
            host.remove(&name);
        }
    }
    for slot in (1..=4).rev() {
        let prefix = format!("backup/score_{slot}.");
        let from: Vec<String> = host
            .list(&prefix)
            .into_iter()
            .filter(|n| matches(n, slot))
            .collect();
        for name in from {
            let date = &name[prefix.len()..prefix.len() + 6];
            host.rename(&name, &format!("backup/score_{}.{date}.bak", slot + 1));
        }
    }
    let t = host.local_time();
    let name = format!(
        "backup/score_1.{:02}{:02}{:02}.bak",
        t.year % 100,
        t.month,
        t.day
    );
    host.write(&name, score);
}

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
