mod app;
mod command;
mod config;
mod doctor;
mod event;
mod file_views;
mod fold_view;
mod ipc;
mod keymap;
mod mouse;
mod options;
mod persist;
mod plugin_cli;
mod plugin_labels;
mod plugin_manager;
mod recovery;
mod session;
mod state;
#[cfg(test)]
mod test_support;
mod text;
mod vim;
mod workspace;
use anyhow::Result;
use app::App;
use file_views::FileViewStore;
use kawi_buffer::Buffer;
use kawi_editor::paths;
use kawi_tui::terminal;
use keymap::Flavor;
use state::StatePaths;
use std::path::Path;

const PLUGIN_MEMORY_REPORT_ENV: &str = "KAWI_PLUGIN_MEMORY_REPORT";

const USAGE: &str = "\
Usage:
  kawi [--no-plugins] [FILE]
  kawi doctor [OPTIONS]
  kawi plugin new <name> [--sdk-path <path>]
  kawi plugin build [directory]
  kawi plugin inspect [directory]
  kawi plugin test [directory] [--no-build]
  kawi plugin api [--json]
  kawi --version
  kawi --help

Run \"kawi doctor --help\" for diagnostics.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if run_utility(&args)? {
        return Ok(());
    }
    if wait_editor_requested(&args) {
        return run_wait_editor(&args);
    }
    let load_plugins = !has_no_plugins(&args);
    let path = parse_cli(args);
    let restore_workspace = path.is_none();
    let cwd = std::env::current_dir()?;
    let paths = StatePaths::resolve();
    if let Some(paths) = paths.as_ref() {
        kawi_syntax::set_user_query_dir(paths.queries.clone());
        #[cfg(feature = "wasm")]
        kawi_plugin::set_wasm_cache_dir(paths.cache.join("wasm"));
    }
    let (session, warning) = load_startup_session(restore_workspace, paths.as_ref(), &cwd);
    let directory = path
        .as_deref()
        .map(|path| paths::absolute(path, &cwd))
        .filter(|path| path.is_dir());
    let buffer = load_buffer(if directory.is_some() { None } else { path })?;
    let mut app = App::new(buffer, Flavor::Vim);
    app.load_state(load_plugins);
    if let Some(paths) = paths.as_ref() {
        app.attach_file_views(FileViewStore::new(paths.views.clone()));
    }
    if let Some(directory) = directory {
        app.open_directory_path(&directory, true);
    }
    apply_startup_session(&mut app, session.as_ref(), warning);
    app.load_file_views();
    schedule_startup_recovery(&mut app, paths.as_ref(), &cwd, !restore_workspace);
    let outcome = run_app(&mut app);
    let report = write_plugin_memory_report(&app);
    if let Err(error) = app.save_file_views() {
        eprintln!("kawi: {error}");
    }
    save_workspace_session(&mut app, restore_workspace, paths.as_ref(), &cwd);
    app.save_state();
    outcome?;
    report
}

fn run_utility(args: &[String]) -> Result<bool> {
    if args.first().is_some_and(|arg| arg == "plugin") {
        plugin_cli::run(&args[1..])?;
        return Ok(true);
    }
    if let Some(exit_code) = doctor::run_cli(args)? {
        std::process::exit(exit_code);
    }
    if args
        .first()
        .is_some_and(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!("{USAGE}");
        return Ok(true);
    }
    if args
        .first()
        .is_some_and(|arg| matches!(arg.as_str(), "-V" | "--version"))
    {
        println!("kawi {}", env!("CARGO_PKG_VERSION"));
        return Ok(true);
    }
    Ok(false)
}

fn has_no_plugins(args: &[String]) -> bool {
    any_before_separator(args, |arg| arg == "--no-plugins")
}

fn any_before_separator(args: &[String], predicate: impl Fn(&str) -> bool) -> bool {
    args.iter()
        .take_while(|arg| arg.as_str() != "--")
        .any(|arg| predicate(arg))
}

fn is_wait_flag(arg: &str) -> bool {
    arg == "--git-editor" || arg == "--wait"
}

fn wait_editor_requested(args: &[String]) -> bool {
    any_before_separator(args, is_wait_flag)
}

fn run_wait_editor(args: &[String]) -> Result<()> {
    let Some(index) = args.iter().position(|arg| is_wait_flag(arg)) else {
        anyhow::bail!("missing editor path");
    };
    let Some(path) = args.get(index + 1) else {
        anyhow::bail!("missing editor path");
    };
    let file = std::path::absolute(Path::new(path))?;
    match ipc::wait(&file) {
        Ok(ipc::WaitOutcome::Saved) => Ok(()),
        Ok(ipc::WaitOutcome::Aborted) => std::process::exit(1),
        Err(error) => {
            eprintln!("kawi: git editor: {error}");
            std::process::exit(1);
        }
    }
}

fn load_startup_session(
    enabled: bool,
    paths: Option<&StatePaths>,
    cwd: &Path,
) -> (Option<session::Session>, Option<String>) {
    if !enabled {
        return (None, None);
    }
    let Some(paths) = paths else {
        return (None, None);
    };
    match session::load_for_cwd(&paths.sessions, cwd) {
        Ok(session) => (session, None),
        Err(warning) => (None, Some(warning)),
    }
}

fn apply_startup_session(
    app: &mut App,
    session: Option<&session::Session>,
    warning: Option<String>,
) {
    let mut warnings: Vec<String> = warning.into_iter().collect();
    if let Some(session) = session {
        warnings.extend(app.restore_session(session));
    }
    if !warnings.is_empty() {
        app.show_startup_warning(warnings.join("\n"));
    }
}

fn schedule_startup_recovery(
    app: &mut App,
    paths: Option<&StatePaths>,
    cwd: &Path,
    restrict_to_open: bool,
) {
    let Some(paths) = paths else {
        return;
    };
    app.schedule_startup_recovery(paths.recovery.clone(), cwd.to_path_buf(), restrict_to_open);
}

fn save_workspace_session(app: &mut App, enabled: bool, paths: Option<&StatePaths>, cwd: &Path) {
    if !enabled {
        return;
    }
    let Some(paths) = paths else {
        return;
    };
    let Some(session) = app.session_snapshot() else {
        return;
    };
    let _ = session::save_for_cwd(&paths.sessions, cwd, &session);
}

fn parse_cli(args: Vec<String>) -> Option<String> {
    select_path(args)
}

fn select_path(args: Vec<String>) -> Option<String> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            return args.next();
        }
        if arg != "--no-plugins" {
            return Some(arg);
        }
    }
    None
}

fn load_buffer(path: Option<String>) -> Result<Buffer> {
    let Some(path) = path else {
        return Ok(Buffer::from_string(""));
    };
    let cwd = std::env::current_dir()?;
    let display = if Path::new(&path).is_absolute() {
        paths::shorten(&paths::absolute(&path, &cwd), &cwd)
    } else {
        path
    };
    Buffer::open(&display)
}

fn run_app(app: &mut App) -> Result<()> {
    let _guard = terminal::init()?;
    app.run()
}

fn write_plugin_memory_report(app: &App) -> Result<()> {
    let Some(path) = std::env::var_os(PLUGIN_MEMORY_REPORT_ENV) else {
        return Ok(());
    };
    let report = serde_json::json!({ "plugins": app.plugin_memory_stats() });
    let text = serde_json::to_string(&report)?;
    crate::persist::write_atomically(Path::new(&path), &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_no_path_without_file() {
        assert_eq!(parse_cli(vec![]), None);
    }

    #[test]
    fn workspace_session_round_trips_through_startup_helpers() {
        let dir = std::env::temp_dir().join(format!(
            "kawi_main_session_{}_{}",
            std::process::id(),
            "roundtrip"
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("alpha.txt");
        std::fs::write(&file, "alpha\n").unwrap();
        let cwd = std::env::current_dir().unwrap();
        let paths = StatePaths {
            config: dir.join("config.toml"),
            config_log: dir.join("config.log"),
            #[cfg(feature = "wasm")]
            cache: dir.join("cache"),
            keymaps: dir.join("keymaps.toml"),
            plugins: dir.join("plugins"),
            installed_plugins: dir.join("installed-plugins"),
            plugin_data: dir.join("plugin-data"),
            plugin_data_dev: dir.join("plugin-data-dev"),
            plugin_lock: dir.join("plugins.lock"),
            plugin_settings: dir.join("plugins.toml"),
            languages: dir.join("languages.toml"),
            debug: dir.join("debug.toml"),
            tasks: dir.join("tasks.toml"),
            themes: dir.join("themes"),
            queries: dir.join("queries"),
            history: dir.join("history"),
            sessions: dir.join("sessions"),
            views: dir.join("views"),
            recovery: dir.join("recovery"),
            undo: dir.join("undo"),
        };
        let mut app = App::new(
            Buffer::from_file(file.to_str().unwrap()).unwrap(),
            Flavor::Vim,
        );
        save_workspace_session(&mut app, true, Some(&paths), &cwd);
        let (session, warning) = load_startup_session(true, Some(&paths), &cwd);
        assert_eq!(warning, None);
        let session = session.expect("session");
        assert_eq!(session.buffers.len(), 1);
        assert_eq!(session.active_window, 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_and_flag_combine() {
        assert_eq!(
            parse_cli(vec!["notes.txt".to_string(), "--no-plugins".to_string()]),
            Some("notes.txt".to_string())
        );
    }

    #[test]
    fn no_plugins_flag_is_not_a_path() {
        assert_eq!(
            parse_cli(vec!["--no-plugins".to_string(), "notes.txt".to_string()]),
            Some("notes.txt".to_string())
        );
        assert!(has_no_plugins(&["--no-plugins".to_string()]));
        assert!(!has_no_plugins(&[
            "--".to_string(),
            "--no-plugins".to_string()
        ]));
    }

    #[test]
    fn separator_treats_flags_as_file_names() {
        assert_eq!(
            parse_cli(vec!["--".to_string(), "--no-plugins".to_string()]),
            Some("--no-plugins".to_string())
        );
    }

    #[test]
    fn separator_hides_wait_flags() {
        assert!(!wait_editor_requested(&[
            "--".to_string(),
            "--wait".to_string(),
            "notes.txt".to_string()
        ]));
    }

    #[test]
    fn wait_flag_before_the_separator_is_seen() {
        assert!(wait_editor_requested(&[
            "--wait".to_string(),
            "notes.txt".to_string()
        ]));
    }
}
