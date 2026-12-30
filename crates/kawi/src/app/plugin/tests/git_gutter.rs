use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kawi_buffer::Buffer;
use kawi_tui::frame::Sign;

use super::common::{load_plugins, temp_dir, wait_until_ready, PLUGIN_INVOCATION_TIMEOUT};
use crate::app::App;
use crate::keymap::Flavor;

const PLUGIN: &str = "git-gutter";
const SOURCE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/plugins/git-gutter"
);
const POLL_INTERVAL: Duration = Duration::from_millis(5);

struct Repo {
    root: std::path::PathBuf,
}

impl Repo {
    fn new(name: &str) -> Self {
        let root = temp_dir(name);
        run_git(&root, &["init", "-q"]);
        run_git(&root, &["config", "user.email", "test@example.com"]);
        run_git(&root, &["config", "user.name", "Test"]);
        Self { root }
    }

    fn commit_tracked(&self, relative: &str, text: &str) {
        fs::write(self.root.join(relative), text).unwrap();
        run_git(&self.root, &["add", relative]);
        run_git(&self.root, &["commit", "-q", "-m", "initial"]);
    }

    fn install_plugin(&self) {
        let directory = self.root.join(PLUGIN);
        fs::create_dir_all(&directory).unwrap();
        let source = Path::new(SOURCE_DIR);
        fs::copy(source.join("plugin.toml"), directory.join("plugin.toml")).unwrap();
        fs::copy(
            source.join("git-gutter.wasm"),
            directory.join("git-gutter.wasm"),
        )
        .unwrap();
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn run_git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn loaded_app(repo: &Repo, relative: &str) -> App {
    repo.install_plugin();
    let path = repo.root.join(relative);
    let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
    app.editor.open_file_buffer(path.to_str().unwrap()).unwrap();
    let warnings = load_plugins(&mut app, &repo.root);
    assert!(warnings.is_empty(), "{warnings:?}");
    wait_until_ready(&mut app, PLUGIN);
    app
}

fn sign_texts(app: &App, rows: usize) -> Vec<Option<String>> {
    let row_numbers: Vec<usize> = (0..rows).collect();
    app.plugin_decorations
        .signs(app.editor.buffer_number(), &row_numbers)
        .into_iter()
        .map(|sign| match sign {
            Some(Sign::Plugin(sign)) => Some(sign.text),
            _ => None,
        })
        .collect()
}

fn wait_until(app: &mut App, condition: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while !condition(app) {
        assert!(Instant::now() < deadline, "git-gutter condition timed out");

        app.poll_plugins();
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn press(app: &mut App, key: KeyEvent) {
    app.handle_key(key).expect("key");
}

fn type_text(app: &mut App, text: &str) {
    press(app, KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    for character in text.chars() {
        press(
            app,
            KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE),
        );
    }
    press(app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
}

#[test]
fn untracked_file_shows_one_sign_per_line() {
    let repo = Repo::new("git-gutter-untracked");
    fs::write(repo.root.join("notes.txt"), "first\nsecond\n").unwrap();
    let mut app = loaded_app(&repo, "notes.txt");

    wait_until(&mut app, |app| {
        sign_texts(app, 2) == vec![Some("┆".to_string()), Some("┆".to_string())]
    });
}

#[test]
fn editing_a_tracked_line_shows_a_changed_sign_after_debounce() {
    let repo = Repo::new("git-gutter-tracked");
    repo.commit_tracked("tracked.txt", "one\ntwo\n");
    let mut app = loaded_app(&repo, "tracked.txt");

    wait_until(&mut app, |app| {
        !app.plugins.in_flight.contains(PLUGIN) && app.plugins.queue_depth(PLUGIN) == 0
    });
    std::thread::sleep(Duration::from_millis(200));
    app.poll_plugins();
    assert_eq!(sign_texts(&app, 2), vec![None, None]);

    type_text(&mut app, "X");
    wait_until(&mut app, |app| {
        sign_texts(app, 2) == vec![Some("┃".to_string()), None]
    });
}

#[test]
fn ignored_file_shows_no_signs() {
    let repo = Repo::new("git-gutter-ignored");
    repo.commit_tracked(".gitignore", "ignored.txt\n");
    fs::write(repo.root.join("ignored.txt"), "hidden\n").unwrap();
    let mut app = loaded_app(&repo, "ignored.txt");

    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        app.poll_plugins();
        std::thread::sleep(POLL_INTERVAL);
    }
    assert_eq!(sign_texts(&app, 1), vec![None]);
}
