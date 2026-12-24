use std::fs;
use std::time::{Duration, Instant};

use kawi_buffer::Buffer;

use super::*;
use crate::keymap::Flavor;
use crate::test_support::temp_dir;

fn app_with_text(text: &str) -> App {
    App::new(Buffer::from_string(text), Flavor::Vim)
}

#[test]
fn prewarm_starts_syntax_for_the_current_buffer() {
    let dir = temp_dir("startup_syntax");
    let path = dir.join("alpha.rs");
    fs::write(&path, "fn main() {}\n").unwrap();
    let mut app = App::new(
        Buffer::from_file(path.to_str().unwrap()).unwrap(),
        Flavor::Vim,
    );
    assert!(app.syntax.is_none());
    app.prewarm_syntax();
    assert!(app.syntax.is_some());
    assert!(!app.syntax_pending);
    assert!(app.syntax_key.is_some());
    assert!(!app.syntax_spans.is_empty());
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn prewarm_skips_buffers_without_syntax() {
    let mut app = app_with_text("plain text\n");
    app.prewarm_syntax();
    assert!(app.syntax.is_none());
}

#[test]
fn start_syntax_prewarm_defers_spans_until_the_next_refresh() {
    let dir = temp_dir("startup_syntax_background");
    let path = dir.join("alpha.html");
    fs::write(&path, "<main>hello</main>\n").unwrap();
    let mut app = App::new(
        Buffer::from_file(path.to_str().unwrap()).unwrap(),
        Flavor::Vim,
    );
    app.start_syntax_prewarm();
    assert!(app.syntax_pending);
    assert!(app.syntax_key.is_some());
    assert!(app.syntax_spans.is_empty());
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn background_prewarm_applies_spans_once_the_worker_finishes() {
    let dir = temp_dir("startup_syntax_background_ready");
    let path = dir.join("alpha.rs");
    fs::write(&path, "// hi\nfn main() {}\n").unwrap();
    let mut app = App::new(
        Buffer::from_file(path.to_str().unwrap()).unwrap(),
        Flavor::Vim,
    );
    app.start_syntax_prewarm();
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.syntax_spans.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        app.refresh_syntax();
    }
    assert!(!app.syntax_pending);
    assert!(!app.syntax_spans.is_empty());
    assert!(app.syntax_spans_cover(&app.syntax_key.expect("syntax key")));
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
