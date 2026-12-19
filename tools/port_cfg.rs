//! Tests and tools ignore the user's port.cfg and save dir; only the game entry points read them.

use std::path::{Path, PathBuf};

use th08::settings::{self, Origin, Settings};

fn check(home: &Path) {
    let dirs = th08::launcher::desktop_dirs();
    assert_eq!(dirs.port_cfg(), Some(home.join("th08/port.cfg")));
    assert_eq!(dirs.save, Some(home.join("th08")));

    let game = Settings::game_environment(dirs.clone());
    assert!(!game.invuln && game.scale == 3);
    assert_eq!(game.origin("scale"), Origin::PortCfg);
    let play = Settings::game_from_args(dirs.clone(), ["--stage".into(), "1".into()]).unwrap();
    assert!(play.scale == 3 && !play.hermetic);
    let shot = Settings::game_from_args(dirs.clone(), ["--shot".into(), "9".into()]).unwrap();
    assert!(shot.scale == 1 && shot.hermetic && shot.storage_dir().is_none());

    for s in [
        Settings::from_environment(dirs.clone()),
        Settings::from_args(dirs.clone(), ["--stage".into(), "1".into()]).unwrap(),
        settings::get().clone(),
    ] {
        assert!(!s.invuln && s.scale == Settings::default().scale);
        assert_eq!(s.origin("invuln"), Origin::Default);
        assert!(s.hermetic);
    }
    assert_eq!(settings::get().dirs.config, None);
    assert_eq!(settings::get().storage_dir(), None);
}

// Own process (integration test): the env changes cannot race the unit tests. The parent adds
// the environment to a child test process with `Command` instead of mutating this process.
#[test]
fn tools_ignore_port_cfg() {
    if std::env::var_os("TH08_PORT_CFG_CHILD").is_some() {
        let Some(home) = std::env::var_os("TH08_PORT_CFG_HOME") else {
            return;
        };
        check(Path::new(&home));
        return;
    }

    let home = std::env::temp_dir().join(format!("th08-port-cfg-test-{}", std::process::id()));
    std::fs::create_dir_all(home.join("th08")).unwrap();
    std::fs::write(home.join("th08/port.cfg"), "invuln = on\nscale = 3\n").unwrap();

    let exe: PathBuf = std::env::current_exe().unwrap();
    let status = std::process::Command::new(exe)
        .args(["--exact", "tools_ignore_port_cfg"])
        .env("TH08_PORT_CFG_CHILD", "1")
        .env("TH08_PORT_CFG_HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env_remove("TH08_INVULN")
        .env_remove("TH08_SCALE")
        .status()
        .unwrap();
    let _ = std::fs::remove_dir_all(&home);
    assert!(status.success(), "env-sensitive child test failed");
}
