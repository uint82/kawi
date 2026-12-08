use std::fs;

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use kawi_buffer::Buffer;
use kawi_tui::frame::{VirtualTextKind, VirtualTextPlacement};
use kawi_tui::icons;
use kawi_tui::text::display_width;

use super::super::MetadataColumns;
use super::{settle, setup};
use crate::app::App;
use crate::keymap::Flavor;
use crate::test_support::temp_dir;

#[test]
fn mouse_maps_metadata_prefix_to_entry_start() {
    let (dir, mut app) = setup("directory_metadata_mouse", &["alpha.txt"], &[]);
    app.sync_active_window();
    let layout = app.window_layout();
    let panes = app.frame_panes(&layout);
    let pane = &panes[0];
    let number = app.editor.buffer_number();
    let width = app
        .directory
        .get(number)
        .unwrap()
        .metadata_width(app.directory_options.metadata)
        .saturating_add(icons::ICON_CELLS);
    assert_eq!(pane.left_width, width);
    assert!(pane.left_width > 0);
    let column = pane.rect.x.saturating_add(app.editor.gutter_width());
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: u16::try_from(column).unwrap(),
        row: u16::try_from(pane.rect.y).unwrap(),
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse(click).expect("click filename");
    assert_eq!(app.cursor_position(), (0, 0));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn directory_metadata_loads_with_the_listing() {
    let dir = temp_dir("directory_metadata_load");
    fs::write(dir.join("alpha.txt"), "hello").unwrap();
    let columns = MetadataColumns::parse("permissions,size,modified").unwrap();
    let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
    app.directory_options.metadata = columns;
    assert!(app.open_directory_path(&dir, true));
    settle(&mut app);
    let number = app.editor.buffer_number();
    let state = app.directory.get(number).unwrap();
    let width = state.metadata_width(columns);
    let text = state.metadata_text(0, columns).unwrap();
    assert!(text.starts_with('-'));
    let fields: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(fields.get(1), Some(&"5"));
    let texts = app.directory_virtual_texts(number, &[0]);
    assert_eq!(texts[0][0].kind, VirtualTextKind::Metadata);
    assert_eq!(texts[0][0].placement, VirtualTextPlacement::BeforeLine);
    assert!(matches!(texts[0][1].kind, VirtualTextKind::Icon(_)));
    let empty = app.directory_virtual_texts(number, &[100]);
    assert_eq!(empty[0][0].text, " ".repeat(width));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn metadata_text_fills_its_column_before_the_icon() {
    let (dir, mut app) = setup("directory_metadata_width", &["alpha.txt"], &[]);
    app.sync_active_window();
    let number = app.editor.buffer_number();
    let width = app
        .directory
        .get(number)
        .unwrap()
        .metadata_width(app.directory_options.metadata);
    let texts = app.directory_virtual_texts(number, &[0]);
    assert_eq!(display_width(&texts[0][0].text), width);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn directory_icons_match_the_entry_kind() {
    let (dir, mut app) = setup("directory_metadata_icons", &["alpha.txt"], &["src"]);
    app.sync_active_window();
    let number = app.editor.buffer_number();
    let rows: Vec<usize> = app
        .directory
        .get(number)
        .unwrap()
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.text.is_empty())
        .map(|(row, _)| row)
        .collect();
    let texts = app.directory_virtual_texts(number, &rows);
    let mut glyphs = Vec::new();
    for row in texts {
        let VirtualTextKind::Icon(icon) = row[1].kind else {
            panic!("expected directory icon");
        };
        glyphs.push(icon.glyph);
    }
    assert!(glyphs.contains(&icons::GENERIC_FOLDER.glyph));
    assert!(glyphs.contains(&icons::for_file("alpha.txt").glyph));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn disabling_icons_removes_the_directory_icon() {
    let (dir, mut app) = setup("directory_metadata_no_icons", &["alpha.txt"], &[]);
    app.sync_active_window();
    app.execute_command_text("set noicons").unwrap();
    let number = app.editor.buffer_number();
    let texts = app.directory_virtual_texts(number, &[0]);
    assert_eq!(texts[0].len(), 1);
    assert_eq!(texts[0][0].kind, VirtualTextKind::Metadata);
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn symlink_targets_are_shown_after_metadata() {
    use std::os::unix::fs::symlink;

    let dir = temp_dir("directory_symlink_target");
    fs::write(dir.join("target.txt"), "hello").unwrap();
    symlink("target.txt", dir.join("link")).unwrap();
    let columns = MetadataColumns::parse("permissions").unwrap();
    let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
    app.directory_options.metadata = columns;
    assert!(app.open_directory_path(&dir, true));
    settle(&mut app);
    let number = app.editor.buffer_number();
    let row = app
        .directory
        .get(number)
        .unwrap()
        .lines
        .iter()
        .position(|line| line.text == "link")
        .unwrap();
    let texts = app.directory_virtual_texts(number, &[row]);
    assert_eq!(texts[0].len(), 3);
    assert_eq!(texts[0][0].kind, VirtualTextKind::Metadata);
    assert_eq!(texts[0][0].placement, VirtualTextPlacement::BeforeLine);
    assert!(matches!(texts[0][1].kind, VirtualTextKind::Icon(_)));
    assert_eq!(texts[0][1].placement, VirtualTextPlacement::BeforeLine);
    assert_eq!(texts[0][2].kind, VirtualTextKind::Metadata);
    assert_eq!(texts[0][2].placement, VirtualTextPlacement::AfterLine);
    assert_eq!(texts[0][2].text, " -> target.txt");
    app.directory_options.metadata = MetadataColumns::default();
    let texts = app.directory_virtual_texts(number, &[row]);
    assert_eq!(texts[0].len(), 2);
    assert!(matches!(texts[0][0].kind, VirtualTextKind::Icon(_)));
    assert_eq!(texts[0][1].placement, VirtualTextPlacement::AfterLine);
    fs::remove_dir_all(dir).unwrap();
}
