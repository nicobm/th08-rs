//! Native entry point: resolves the game folder and runs the game directly.

/// Re-runs this executable with `FONTCONFIG_FILE` in its environment. `exec` replaces the
/// process, so the event loop never sees a mutated global environment. A failed exec leaves
/// the current process to continue without the font override.
fn reexec_with_fontconfig(path: std::path::PathBuf) {
    use std::os::unix::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("warning: could not locate this executable for FONTCONFIG_FILE");
        return;
    };
    let err = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env("FONTCONFIG_FILE", path)
        .exec();
    eprintln!("warning: could not re-exec with FONTCONFIG_FILE: {err}");
}

fn main() {
    if let Some(path) = th08::platform::csd_font::configure(th08::app::WINDOW_TITLE) {
        reexec_with_fontconfig(path);
    }
    let logger = env_logger::Builder::from_default_env().build();
    let max = logger.filter();
    th08::crashlog::Tee::install(Box::new(logger), max);
    let mut s = match th08::settings::Settings::game_from_args(
        th08::startup::desktop_dirs(),
        std::env::args().skip(1),
    ) {
        Ok(s) => s,
        Err(e) => e.exit(),
    };
    th08::crashlog::set_dir(s.dirs.config.as_deref());
    th08::crashlog::install_panic_hook();
    let dir = match th08::startup::resolve_game_dir(&s) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            th08::crashlog::report("start-up failure", &e, None);
            std::process::exit(1);
        }
    };
    s.game_dir = Some(dir.clone());
    th08::app::run(th08::sources::native(dir), s);
}
