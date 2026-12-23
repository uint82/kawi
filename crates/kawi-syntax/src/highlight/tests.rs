use ropey::Rope;

use super::*;
use crate::limits::{MAX_LINE_BYTES, WINDOW_PARSE_BYTES};
use crate::span::SyntaxKey;
use support::{highlight, name_at, request};

mod ada;
mod ada_tokens;
mod ada_types;
mod adl;
mod adl_tokens;
mod adl_types;
mod bash;
mod c;
mod captures;
mod cpp;
mod csharp;
mod css;
mod go;
mod html;
mod injections;
mod java;
mod java_tokens;
mod javascript;
mod json;
mod languages;
mod lua;
mod lua_tokens;
mod markdown;
mod php;
mod php_tokens;
mod python;
mod queries;
mod ruby;
mod ruby_tokens;
mod rust;
mod sql;
mod sql_tokens;
mod stability;
mod support;
mod typescript;
mod yaml;
mod yaml_tokens;

#[test]
fn multiline_comments_reach_the_visible_window() {
    let text = "fn main() {\n    /* first\n    second\n    third */\n    let x = 1;\n}\n";
    let spans = highlight(LanguageId::Rust, text, 2, 3);
    assert_eq!(name_at(&spans, 2, 4), Some("comment"));
    assert_eq!(name_at(&spans, 1, 4), Some("comment"));
}

#[test]
fn incremental_parse_updates_later_rows() {
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::new(LanguageId::Rust);
    let first = "fn main() {\n    let x = 1;\n}\n";
    let spans = document.update(&request(first, 0, 3, 1), &runtime).1;
    assert_eq!(name_at(&spans, 1, 4), Some("keyword"));
    let second = "/*\nfn main() {\n    let x = 1;\n}\n";
    let spans = document.update(&request(second, 0, 4, 2), &runtime).1;
    assert_eq!(name_at(&spans, 1, 0), Some("comment"));
    assert_eq!(name_at(&spans, 2, 4), Some("comment"));
}

#[test]
fn unicode_columns_use_characters() {
    let text = "let s = \"é\"; // tail\n";
    let spans = highlight(LanguageId::Rust, text, 0, 1);
    let comment = text.find("//").expect("comment");
    let column = text[..comment].chars().count();
    assert_eq!(name_at(&spans, 0, column), Some("comment"));
}

#[test]
fn large_files_use_bounded_windows() {
    let text = "# marker\n".repeat(60_000);
    assert!(text.len() > WINDOW_PARSE_BYTES);
    let runtime = Runtime::new(LanguageId::Python).expect("runtime");
    let mut document = Document::new(LanguageId::Python);
    let key = SyntaxKey {
        document: 1,
        revision: 1,
        top: 30_000,
        end: 30_020,
        language: LanguageId::Python,
    };
    let first = SyntaxRequest {
        base_revision: 0,
        edits: Vec::new(),
        key,
        text: Rope::from_str(&text),
    };
    let (window, spans) = document.update(&first, &runtime);
    assert!(document.large);
    assert_eq!(window, 29_000..31_020);
    assert_eq!(document.window_rows, 29_000..31_020);
    assert_eq!(name_at(&spans, 30_000, 0), Some("comment"));

    let second = SyntaxRequest {
        base_revision: 0,
        edits: Vec::new(),
        key: SyntaxKey {
            top: 40_000,
            end: 40_020,
            ..key
        },
        text: Rope::from_str(&text),
    };
    let (window, spans) = document.update(&second, &runtime);
    assert_eq!(window, 39_000..41_020);
    assert_eq!(document.window_rows, 39_000..41_020);
    assert_eq!(name_at(&spans, 40_000, 0), Some("comment"));
}

#[test]
fn windowed_documents_bound_small_files_to_the_viewport() {
    let text = "// marker\n".repeat(3_000);
    assert!(text.len() < WINDOW_PARSE_BYTES);
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::windowed(LanguageId::Rust, RuntimeCache::new());
    let (window, spans) = document.update(&request(&text, 1_500, 1_520, 1), &runtime);
    assert!(document.large);
    assert_eq!(window, 500..2_520);
    assert_eq!(document.window_rows, 500..2_520);
    assert_eq!(name_at(&spans, 1_500, 0), Some("comment"));
}

#[test]
fn cancelled_updates_return_no_spans() {
    let text = "// marker\n".repeat(3_000);
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::windowed(LanguageId::Rust, RuntimeCache::new());
    let (_, spans) =
        document.update_with_cancel(&request(&text, 1_500, 1_520, 1), &runtime, &|| true);
    assert!(spans.is_empty());
    assert!(document.tree.is_none());
}

#[test]
fn first_paint_parses_only_the_viewport_window() {
    let text = "// marker\n".repeat(3_000);
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::new(LanguageId::Rust);
    let (window, spans) = document.first_paint(&request(&text, 1_500, 1_520, 1), &runtime);
    assert!(document.large);
    assert_eq!(window, 500..2_520);
    assert_eq!(name_at(&spans, 1_500, 0), Some("comment"));
}

#[test]
fn large_file_edits_refresh_the_window() {
    let text = "# marker\n".repeat(60_000);
    let runtime = Runtime::new(LanguageId::Python).expect("runtime");
    let mut document = Document::new(LanguageId::Python);
    let key = SyntaxKey {
        document: 1,
        revision: 1,
        top: 0,
        end: 20,
        language: LanguageId::Python,
    };
    document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key,
            text: Rope::from_str(&text),
        },
        &runtime,
    );
    let edited = text.replacen("# marker", "# changed", 1);
    let (_, spans) = document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key: SyntaxKey { revision: 2, ..key },
            text: Rope::from_str(&edited),
        },
        &runtime,
    );
    assert!(document.large);
    assert_eq!(document.window_rows, 0..1_020);
    assert_eq!(name_at(&spans, 0, 0), Some("comment"));
}

#[test]
fn windowed_edits_keep_new_windows_correct() {
    let text = "# marker\n".repeat(60_000);
    let runtime = Runtime::new(LanguageId::Python).expect("runtime");
    let mut document = Document::new(LanguageId::Python);
    let key = SyntaxKey {
        document: 1,
        revision: 1,
        top: 0,
        end: 20,
        language: LanguageId::Python,
    };
    document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key,
            text: Rope::from_str(&text),
        },
        &runtime,
    );
    let edited = text.replacen("# marker", "# changed", 1);
    document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key: SyntaxKey { revision: 2, ..key },
            text: Rope::from_str(&edited),
        },
        &runtime,
    );
    let (_, spans) = document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key: SyntaxKey {
                revision: 2,
                top: 40_000,
                end: 40_020,
                ..key
            },
            text: Rope::from_str(&edited),
        },
        &runtime,
    );
    assert_eq!(name_at(&spans, 40_000, 0), Some("comment"));
}

#[test]
fn shrinking_a_large_document_restores_a_full_tree() {
    let text = "# marker\n".repeat(60_000);
    let runtime = Runtime::new(LanguageId::Python).expect("runtime");
    let mut document = Document::new(LanguageId::Python);
    let key = SyntaxKey {
        document: 1,
        revision: 1,
        top: 30_000,
        end: 30_020,
        language: LanguageId::Python,
    };
    document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key,
            text: Rope::from_str(&text),
        },
        &runtime,
    );
    let small = "def main():\n    return True\n";
    let (_, spans) = document.update(
        &SyntaxRequest {
            base_revision: 0,
            edits: Vec::new(),
            key: SyntaxKey {
                revision: 2,
                top: 0,
                end: 2,
                ..key
            },
            text: Rope::from_str(small),
        },
        &runtime,
    );
    assert!(!document.large);
    assert_eq!(document.window_rows, 0..text::line_count(&document.text));
    assert_eq!(name_at(&spans, 0, 0), Some("keyword.function"));
}

#[test]
fn long_lines_are_left_plain() {
    let long = format!("{} // tail\n", "a".repeat(MAX_LINE_BYTES + 1));
    let text = format!("{long}fn main() {{}}\n");
    let spans = highlight(LanguageId::Rust, &text, 0, 2);
    assert_eq!(name_at(&spans, 0, 0), None);
    assert_eq!(name_at(&spans, 1, 0), Some("keyword.function"));
}

#[test]
fn supplied_edits_update_the_tree_incrementally() {
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::new(LanguageId::Rust);
    document.update(&request("fn main() {}\n", 0, 1, 1), &runtime);

    let edited = "// note\nfn main() {}\n";
    let request = SyntaxRequest {
        key: SyntaxKey {
            document: 1,
            revision: 2,
            top: 0,
            end: 2,
            language: LanguageId::Rust,
        },
        base_revision: 1,
        edits: vec![SyntaxEdit {
            start: 0,
            end: 0,
            text: "// note\n".to_string(),
        }],
        text: Rope::from_str(edited),
    };
    let spans = document.update(&request, &runtime).1;
    assert_eq!(name_at(&spans, 0, 0), Some("comment"));
    assert_eq!(name_at(&spans, 1, 0), Some("keyword.function"));
}

#[test]
fn supplied_edits_apply_in_sequence() {
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::new(LanguageId::Rust);
    document.update(&request("alpha beta\n", 0, 1, 1), &runtime);

    let edited = "one alpha beta two\n";
    let request = SyntaxRequest {
        key: SyntaxKey {
            document: 1,
            revision: 2,
            top: 0,
            end: 2,
            language: LanguageId::Rust,
        },
        base_revision: 1,
        edits: vec![
            SyntaxEdit {
                start: 0,
                end: 0,
                text: "one ".to_string(),
            },
            SyntaxEdit {
                start: 10,
                end: 10,
                text: " two".to_string(),
            },
        ],
        text: Rope::from_str(edited),
    };
    document.update(&request, &runtime);
    assert_eq!(document.text.to_string(), edited);
}

#[test]
fn mismatched_edit_base_falls_back_to_the_snapshot() {
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::new(LanguageId::Rust);
    document.update(&request("fn main() {}\n", 0, 1, 1), &runtime);

    let edited = "/* note */\nfn main() {}\n";
    let request = SyntaxRequest {
        key: SyntaxKey {
            document: 1,
            revision: 2,
            top: 0,
            end: 2,
            language: LanguageId::Rust,
        },
        base_revision: 0,
        edits: vec![SyntaxEdit {
            start: 0,
            end: 0,
            text: "/* note */\n".to_string(),
        }],
        text: Rope::from_str(edited),
    };
    let spans = document.update(&request, &runtime).1;
    assert_eq!(name_at(&spans, 0, 0), Some("comment"));
    assert_eq!(name_at(&spans, 1, 0), Some("keyword.function"));
}

#[test]
fn invalid_edits_recover_from_the_snapshot() {
    let runtime = Runtime::new(LanguageId::Rust).expect("runtime");
    let mut document = Document::new(LanguageId::Rust);
    document.update(&request("fn main() {}\n", 0, 1, 1), &runtime);

    let edited = "// fixed\nfn main() {}\n";
    let request = SyntaxRequest {
        key: SyntaxKey {
            document: 1,
            revision: 2,
            top: 0,
            end: 2,
            language: LanguageId::Rust,
        },
        base_revision: 1,
        edits: vec![SyntaxEdit {
            start: 999,
            end: 999,
            text: "// fixed\n".to_string(),
        }],
        text: Rope::from_str(edited),
    };
    let spans = document.update(&request, &runtime).1;
    assert_eq!(name_at(&spans, 0, 0), Some("comment"));
    assert_eq!(name_at(&spans, 1, 0), Some("keyword.function"));
}
