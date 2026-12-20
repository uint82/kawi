use anyhow::Result;
use kawi_editor::paths::home_dir;
use kawi_editor::{Editor, HistoryEntries};
use std::fs;
use std::path::{Path, PathBuf};

use crate::persist::write_atomically;

#[derive(Debug)]
pub struct StatePaths {
    pub config: PathBuf,
    pub config_log: PathBuf,
    #[cfg(feature = "wasm")]
    pub cache: PathBuf,
    pub keymaps: PathBuf,
    pub plugins: PathBuf,
    pub installed_plugins: PathBuf,
    pub plugin_data: PathBuf,
    pub plugin_data_dev: PathBuf,
    pub plugin_lock: PathBuf,
    pub plugin_settings: PathBuf,
    pub languages: PathBuf,
    pub debug: PathBuf,
    pub tasks: PathBuf,
    pub themes: PathBuf,
    pub queries: PathBuf,
    pub history: PathBuf,
    pub sessions: PathBuf,
    pub views: PathBuf,
    pub recovery: PathBuf,
    pub undo: PathBuf,
}

impl StatePaths {
    pub fn resolve() -> Option<Self> {
        let config = xdg_dir("XDG_CONFIG_HOME", ".config")?;
        let data = xdg_dir("XDG_DATA_HOME", ".local/share")?;
        let state = xdg_dir("XDG_STATE_HOME", ".local/state")?;
        #[cfg(feature = "wasm")]
        let cache = xdg_dir("XDG_CACHE_HOME", ".cache")?;
        Some(Self {
            config: config.join("kawi/config.toml"),
            config_log: state.join("kawi/config.log"),
            #[cfg(feature = "wasm")]
            cache: cache.join("kawi"),
            keymaps: config.join("kawi/keymaps.toml"),
            plugins: config.join("kawi/plugins"),
            installed_plugins: data.join("kawi/plugins"),
            plugin_data: data.join("kawi/plugin-data"),
            plugin_data_dev: data.join("kawi/plugin-data-dev"),
            plugin_lock: config.join("kawi/plugins.lock"),
            plugin_settings: config.join("kawi/plugins.toml"),
            languages: config.join("kawi/languages.toml"),
            debug: config.join("kawi/debug.toml"),
            tasks: config.join("kawi/tasks.toml"),
            themes: config.join("kawi/themes"),
            queries: config.join("kawi/queries"),
            history: state.join("kawi/history"),
            sessions: state.join("kawi/sessions"),
            views: state.join("kawi/views"),
            recovery: state.join("kawi/recovery"),
            undo: state.join("kawi/undo"),
        })
    }
}

pub fn load(editor: &mut Editor, paths: &StatePaths) {
    editor.load_history(load_history(&paths.history));
}

pub fn save(editor: &Editor, paths: &StatePaths) -> Result<()> {
    save_history(&paths.history, &editor.history_entries())
}

fn load_history(path: &Path) -> HistoryEntries {
    let Ok(text) = fs::read_to_string(path) else {
        return HistoryEntries::default();
    };
    let mut entries = HistoryEntries::default();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match line.chars().next() {
            Some(':') => entries.command.push(line[1..].to_string()),
            Some('/') => entries.search.push(line[1..].to_string()),
            _ => {}
        }
    }
    entries
}

fn save_history(path: &Path, entries: &HistoryEntries) -> Result<()> {
    let mut text = String::new();
    append_entries(&mut text, ':', &entries.command);
    append_entries(&mut text, '/', &entries.search);
    write_atomically(path, &text)
}

fn append_entries(text: &mut String, marker: char, entries: &[String]) {
    for entry in entries {
        text.push(marker);
        text.push_str(entry);
        text.push('\n');
    }
}

fn xdg_dir(variable: &str, fallback: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(variable) {
        let path = PathBuf::from(dir);
        if path.is_absolute() {
            return Some(path);
        }
    }
    Some(home_dir()?.join(fallback))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kawi_buffer::Buffer;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kawi_state_{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn editor() -> Editor {
        Editor::new(Buffer::from_string("text"))
    }

    fn paths(dir: &Path) -> StatePaths {
        StatePaths {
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
        }
    }

    #[test]
    fn history_round_trips_through_the_file() {
        let dir = temp_dir("history_roundtrip");
        let path = dir.join("history");
        let entries = HistoryEntries {
            command: vec!["write".to_string(), "echo \"quoted\"".to_string()],
            search: vec!["alpha".to_string(), "  spaced".to_string()],
        };
        save_history(&path, &entries).unwrap();
        assert_eq!(load_history(&path), entries);
    }

    #[test]
    fn history_load_ignores_unknown_lines() {
        let dir = temp_dir("history_unknown");
        let path = dir.join("history");
        fs::write(&path, "junk\n:keep\n\n/pattern\r\n").unwrap();
        let entries = load_history(&path);
        assert_eq!(entries.command, vec!["keep"]);
        assert_eq!(entries.search, vec!["pattern"]);
    }

    #[test]
    fn history_load_missing_file_is_empty() {
        let dir = temp_dir("history_missing");
        assert_eq!(
            load_history(&dir.join("history")),
            HistoryEntries::default()
        );
    }

    #[test]
    fn state_load_applies_history() {
        let dir = temp_dir("load_applies");
        let paths = paths(&dir);
        fs::write(&paths.history, ":first\n:second\n/search\n").unwrap();
        let mut editor = editor();
        load(&mut editor, &paths);
        let entries = editor.history_entries();
        assert_eq!(entries.command, vec!["first", "second"]);
        assert_eq!(entries.search, vec!["search"]);
    }

    #[test]
    fn state_save_writes_the_editor_history() {
        let dir = temp_dir("save_editor");
        let paths = paths(&dir);
        let mut editor = editor();
        editor.load_history(HistoryEntries {
            command: vec!["write".to_string()],
            search: vec!["needle".to_string()],
        });
        save(&editor, &paths).unwrap();
        assert_eq!(
            fs::read_to_string(&paths.history).unwrap(),
            ":write\n/needle\n"
        );
    }
}
