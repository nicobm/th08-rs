//! Native entry point: handles the CLI, resolves the game folder and runs the game directly.

use std::path::{Path, PathBuf};

#[derive(Default)]
struct LaunchArgs {
    assets: Option<PathBuf>,
    positional_zip: Option<PathBuf>,
    settings_args: Vec<String>,
}

enum Cli {
    Help,
    Verify(Option<PathBuf>),
    Install(Option<PathBuf>),
    Launch(LaunchArgs),
    Usage(String),
    Unknown(String),
}

fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

fn flag_is_bool_no(name: &str) -> bool {
    name.strip_prefix("no-")
        .or_else(|| name.strip_prefix("no_"))
        .and_then(th08::settings::find)
        .is_some_and(th08::settings::Entry::is_bool)
}

fn parse_cli(args: &[String]) -> Cli {
    match args.first().map(String::as_str) {
        None => Cli::Launch(LaunchArgs::default()),
        Some("-h" | "--help" | "help") => Cli::Help,
        Some("verify") => Cli::Verify(args.get(1).map(PathBuf::from)),
        Some("install") => Cli::Install(args.get(1).map(PathBuf::from)),
        Some(_) => parse_launch_args(args),
    }
}

fn parse_launch_args(args: &[String]) -> Cli {
    let mut launch = LaunchArgs::default();
    let mut positional = 0usize;
    let mut i = 0usize;
    let mut after_double_dash = false;

    while i < args.len() {
        let arg = &args[i];
        if after_double_dash {
            if !push_positional(&mut launch, &mut positional, arg) {
                return Cli::Unknown(arg.clone());
            }
            i += 1;
            continue;
        }
        if arg == "--" {
            launch.settings_args.push(arg.clone());
            after_double_dash = true;
            i += 1;
            continue;
        }
        if arg == "-h" || arg == "--help" {
            return Cli::Help;
        }
        if arg == "--assets" {
            let Some(value) = args.get(i + 1) else {
                return Cli::Usage("Usage: th08 --assets <DIR>".into());
            };
            if value.is_empty() {
                return Cli::Usage("Usage: th08 --assets <DIR>".into());
            }
            launch.assets = Some(PathBuf::from(value));
            i += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--assets=") {
            if value.is_empty() {
                return Cli::Usage("Usage: th08 --assets <DIR>".into());
            }
            launch.assets = Some(PathBuf::from(value));
            i += 1;
            continue;
        }
        if let Some(rest) = arg.strip_prefix("--") {
            let (name, inline) = match rest.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (rest, None),
            };
            if flag_is_bool_no(name) {
                if inline.is_some() {
                    return Cli::Usage(format!("{arg}: a `--no-` flag takes no value"));
                }
                launch.settings_args.push(arg.clone());
                i += 1;
                continue;
            }
            let Some(entry) = th08::settings::find(name) else {
                return Cli::Unknown(arg.clone());
            };
            if entry.is_bool() {
                // Mirror `settings::join_bool_values`: a boolean only takes a separate
                // on/off word, which clap then sees as `--flag=value`.
                let looks_bool = args
                    .get(i + 1)
                    .filter(|v| !v.trim().is_empty())
                    .is_some_and(|v| th08::settings::parse_bool(v).is_ok());
                if inline.is_none() && looks_bool {
                    let value = args[i + 1].clone();
                    launch.settings_args.push(format!("{arg}={value}"));
                    i += 2;
                } else {
                    launch.settings_args.push(arg.clone());
                    i += 1;
                }
                continue;
            }
            launch.settings_args.push(arg.clone());
            if inline.is_none()
                && let Some(value) = args.get(i + 1)
                && (!value.starts_with('-') || value == "-")
            {
                launch.settings_args.push(value.clone());
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            return Cli::Unknown(arg.clone());
        }
        if !push_positional(&mut launch, &mut positional, arg) {
            return Cli::Unknown(arg.clone());
        }
        i += 1;
    }

    if launch.positional_zip.is_some() && launch.assets.is_some() {
        return Cli::Usage("th08: cannot combine a positional ZIP with --assets <DIR>".into());
    }
    Cli::Launch(launch)
}

fn push_positional(launch: &mut LaunchArgs, positional: &mut usize, arg: &str) -> bool {
    if *positional > 0 {
        return false;
    }
    *positional += 1;
    let path = Path::new(arg);
    if is_zip_path(path) {
        launch.positional_zip = Some(path.to_path_buf());
        true
    } else if path.is_dir() {
        // Keep the historical positional game folder for Settings, including its configured-source
        // precedence. A bare word that is not an existing folder is an unknown argument.
        launch.settings_args.push(arg.to_owned());
        true
    } else {
        false
    }
}

/// Re-runs this executable with `FONTCONFIG_FILE` in its environment. `exec` replaces the
/// process, so the event loop never sees a mutated global environment. A failed exec leaves
/// the current process to continue without the font override.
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

fn print_help() {
    th08::installer::print_cli_help();
    let help = th08::settings::command(&th08::startup::desktop_dirs()).render_help();
    println!("\nSettings (also accepted as --key=value and TH08_* environment variables):\n{help}");
}

fn validate_settings_args(args: &[String]) {
    if let Err(e) = th08::settings::command(&th08::startup::desktop_dirs())
        .try_get_matches_from(std::iter::once("th08".to_owned()).chain(args.iter().cloned()))
    {
        e.exit();
    }
}

fn fail_install(message: impl std::fmt::Display) -> ! {
    eprintln!("Error: {message}");
    std::process::exit(1);
}

fn run_launch(mut launch: LaunchArgs) {
    if let Some(dir) = &launch.assets
        && is_zip_path(dir)
    {
        eprintln!(
            "{} is a .zip archive. Install it into ~/.local first:\n  th08 install {:?}",
            dir.display(),
            dir
        );
        std::process::exit(2);
    }

    // Reject bad flags before a positional ZIP can write anything, and before fontconfig or
    // any game initialization.
    validate_settings_args(&launch.settings_args);

    if let Some(zip) = launch.positional_zip.take() {
        let paths = match th08::installer::user_install_paths() {
            Ok(paths) => paths,
            Err(e) => fail_install(e),
        };
        let report = match th08::installer::install_from_source(&zip, &paths) {
            Ok(report) => report,
            Err(e) => fail_install(e),
        };
        th08::installer::print_install_report(&report);
        launch.assets = Some(report.paths.data_dir);
    }

    let mut launch_args = Vec::new();
    if let Some(assets) = &launch.assets {
        launch_args.push("--assets".to_owned());
        launch_args.push(assets.to_string_lossy().into_owned());
    }
    launch_args.extend(launch.settings_args.iter().cloned());

    if let Some(path) = th08::platform::csd_font::configure(th08::app::WINDOW_TITLE) {
        reexec_with_fontconfig(path, &launch_args);
    }

    let logger = env_logger::Builder::from_default_env().build();
    let max = logger.filter();
    th08::crashlog::Tee::install(Box::new(logger), max);
    let mut s = match th08::settings::Settings::game_from_args(
        th08::startup::desktop_dirs(),
        launch.settings_args,
    ) {
        Ok(s) => s,
        Err(e) => e.exit(),
    };
    th08::crashlog::set_dir(s.dirs.config.as_deref());
    th08::crashlog::install_panic_hook();
    let dir = match th08::startup::resolve_game_dir(&s, launch.assets.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            th08::crashlog::report("start-up failure", &e, None);
            th08::installer::print_missing_assets_help();
            std::process::exit(2);
        }
    };
    s.game_dir = Some(dir.clone());
    th08::app::run(th08::sources::native(dir), s);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_cli(&args) {
        Cli::Help => print_help(),
        Cli::Verify(source) => {
            let Some(source) = source else {
                eprintln!("Usage: th08 verify <DIR_OR_ZIP>");
                std::process::exit(2);
            };
            match th08::installer::verify_source(&source) {
                Ok(report) => {
                    th08::installer::print_verify_report(&report);
                    std::process::exit(0);
                }
                Err(e) => fail_install(e),
            }
        }
        Cli::Install(source) => {
            let Some(source) = source else {
                th08::installer::print_missing_assets_help();
                std::process::exit(2);
            };
            let paths = match th08::installer::user_install_paths() {
                Ok(paths) => paths,
                Err(e) => fail_install(e),
            };
            match th08::installer::install_from_source(&source, &paths) {
                Ok(report) => {
                    th08::installer::print_install_report(&report);
                    std::process::exit(0);
                }
                Err(e) => fail_install(e),
            }
        }
        Cli::Launch(launch) => run_launch(launch),
        Cli::Usage(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
        Cli::Unknown(arg) => {
            eprintln!("Unknown argument: {arg}");
            println!();
            th08::installer::print_cli_help();
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn help_commands() {
        assert!(matches!(parse_cli(&strings(&["--help"])), Cli::Help));
        assert!(matches!(parse_cli(&strings(&["-h"])), Cli::Help));
        assert!(matches!(parse_cli(&strings(&["help"])), Cli::Help));
        assert!(matches!(
            parse_cli(&strings(&["--font", "Noto", "--help"])),
            Cli::Help
        ));
    }

    #[test]
    fn install_and_verify_are_headless_commands() {
        match parse_cli(&strings(&["verify"])) {
            Cli::Verify(None) => {}
            _ => panic!("expected verify without a source"),
        }
        match parse_cli(&strings(&["verify", "folder"])) {
            Cli::Verify(Some(path)) => assert_eq!(path, PathBuf::from("folder")),
            _ => panic!("expected verify with a source"),
        }
        match parse_cli(&strings(&["install", "game.zip"])) {
            Cli::Install(Some(path)) => assert_eq!(path, PathBuf::from("game.zip")),
            _ => panic!("expected install with a source"),
        }
    }

    #[test]
    fn launch_parses_assets_and_settings() {
        let Cli::Launch(launch) = parse_cli(&strings(&[
            "--assets",
            "game",
            "--vsync",
            "off",
            "--font",
            "Noto Sans",
        ])) else {
            panic!("expected launch");
        };
        assert_eq!(launch.assets, Some(PathBuf::from("game")));
        assert_eq!(
            launch.settings_args,
            strings(&["--vsync=off", "--font", "Noto Sans"])
        );

        let Cli::Launch(launch) = parse_cli(&strings(&["--assets=game", "--vsync"])) else {
            panic!("expected launch");
        };
        assert_eq!(launch.assets, Some(PathBuf::from("game")));
        assert_eq!(launch.settings_args, strings(&["--vsync"]));

        // `--key=value` forms, including the normalized `--bool=value` passed across the fontconfig re-exec.
        let Cli::Launch(launch) = parse_cli(&strings(&[
            "--assets=game",
            "--stage=4a",
            "--unlock=1",
            "--no-vsync",
            "--unlock",
            "off",
        ])) else {
            panic!("expected launch");
        };
        assert_eq!(launch.assets, Some(PathBuf::from("game")));
        assert_eq!(
            launch.settings_args,
            strings(&[
                "--stage=4a",
                "--unlock=1",
                "--no-vsync",
                "--unlock=off"
            ])
        );
        assert!(matches!(
            parse_cli(&strings(&["--no-vsync=on"])),
            Cli::Usage(_)
        ));
    }

    #[test]
    fn positional_zip_is_kept_out_of_settings() {
        let Cli::Launch(launch) = parse_cli(&strings(&["game.ZIP", "--seed", "4"])) else {
            panic!("expected launch");
        };
        assert_eq!(launch.positional_zip, Some(PathBuf::from("game.ZIP")));
        assert!(launch.assets.is_none());
        assert_eq!(launch.settings_args, strings(&["--seed", "4"]));
    }

    #[test]
    fn unknown_arguments_are_reported() {
        let absent = std::env::temp_dir()
            .join(format!("th08-absent-{}", std::process::id()))
            .to_string_lossy()
            .into_owned();
        assert!(!Path::new(&absent).exists());
        assert!(matches!(
            parse_cli(&strings(&["--bogus"])),
            Cli::Unknown(arg) if arg == "--bogus"
        ));
        assert!(matches!(
            parse_cli(&strings(&[&absent])),
            Cli::Unknown(arg) if arg == absent
        ));
        assert!(matches!(
            parse_cli(&strings(&["--assets"])),
            Cli::Usage(_)
        ));
    }
}
