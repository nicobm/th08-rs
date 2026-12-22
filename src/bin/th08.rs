//! Native entry point and minimal CLI: launch the game directly from `--assets` / installed data / cwd, or run
//! the headless `verify` and rootless `install` commands.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

/// Re-runs this executable with `FONTCONFIG_FILE` in its environment so Wayland CSD title bars can render the
/// Japanese window title. `exec` replaces the process (Edition 2024 makes `set_var` unsafe).
fn reexec_with_fontconfig(path: PathBuf, args: &[String]) {
    use std::os::unix::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("warning: could not locate this executable for FONTCONFIG_FILE");
        return;
    };
    let err = std::process::Command::new(exe)
        .args(args)
        .env("FONTCONFIG_FILE", path)
        .exec();
    eprintln!("warning: could not re-exec with FONTCONFIG_FILE: {err}");
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("Error: {message}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut explicit_assets: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => {
                th08::installer::print_cli_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" | "version" => {
                th08::installer::print_cli_version();
                return ExitCode::SUCCESS;
            }
            "verify" => {
                let Some(source) = args.get(i + 1) else {
                    eprintln!("Usage: th08 verify <DIR_OR_ZIP>");
                    return ExitCode::from(2);
                };
                return match th08::installer::verify_source(Path::new(source)) {
                    Ok(report) => {
                        th08::installer::print_verify_report(&report);
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                };
            }
            "install" => {
                let Some(source) = args.get(i + 1) else {
                    th08::installer::print_missing_assets_help();
                    return ExitCode::from(2);
                };
                let paths = match th08::installer::user_install_paths() {
                    Ok(paths) => paths,
                    Err(e) => return fail(e),
                };
                return match th08::installer::install_from_source(Path::new(source), &paths) {
                    Ok(report) => {
                        th08::installer::print_install_report(&report);
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                };
            }
            "--assets" => {
                let Some(path) = args.get(i + 1) else {
                    eprintln!("Usage: th08 --assets <DIR>");
                    return ExitCode::from(2);
                };
                explicit_assets = Some(PathBuf::from(path));
                i += 2;
                continue;
            }
            other if other.starts_with("--assets=") => {
                let value = &other["--assets=".len()..];
                if value.is_empty() {
                    eprintln!("Usage: th08 --assets <DIR>");
                    return ExitCode::from(2);
                }
                explicit_assets = Some(PathBuf::from(value));
                i += 1;
                continue;
            }
            other => {
                eprintln!("Unknown argument: {other}\n");
                th08::installer::print_cli_help();
                return ExitCode::from(2);
            }
        }
    }

    if let Some(dir) = &explicit_assets
        && is_zip(dir)
    {
        eprintln!(
            "{} is a .zip archive. Install it into ~/.local first:\n  th08 install {:?}",
            dir.display(),
            dir
        );
        return ExitCode::from(2);
    }

    let dir = match th08::startup::resolve_game_dir(explicit_assets.as_deref()) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("{e}");
            th08::installer::print_missing_assets_help();
            return ExitCode::from(2);
        }
    };
    let _ = std::fs::create_dir_all(dir.join("replay"));

    if let Some(path) = th08::platform::csd_font::configure(th08::unsorted4418c0::WINDOW_TITLE) {
        reexec_with_fontconfig(path, &args);
    }

    let logger = env_logger::Builder::from_default_env().build();
    let max = logger.filter();
    th08::crashlog::Tee::install(Box::new(logger), max);
    th08::crashlog::set_dir(Some(&dir));
    th08::crashlog::install_panic_hook();
    let _instance = match th08::single_instance::SingleInstance::acquire() {
        Ok(lock) => Some(lock),
        Err(th08::single_instance::LockError::AlreadyRunning) => {
            log::error!("{}", th08::single_instance::ALREADY_RUNNING);
            eprintln!("{}", th08::single_instance::ALREADY_RUNNING);
            return ExitCode::FAILURE;
        }
        Err(e) => {
            log::warn!("single-instance lock: {e}");
            None
        }
    };
    let s = th08::settings::Settings::for_game(dir.clone());
    th08::unsorted4418c0::run(th08::sources::native(dir), s);
    ExitCode::SUCCESS
}
