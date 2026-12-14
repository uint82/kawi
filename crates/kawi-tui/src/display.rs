use kawi_buffer::unicode;

pub fn screen_col(text: &str, chars: usize, tabstop: usize) -> usize {
    let mut screen: usize = 0;
    for grapheme in unicode::graphemes(text) {
        if grapheme.start() >= chars {
            break;
        }
        screen = screen.saturating_add(unicode::cluster_width(grapheme.text(), screen, tabstop));
    }
    screen
}

pub fn screen_len(text: &str, tabstop: usize) -> usize {
    screen_col(text, unicode::char_count(text), tabstop)
}

pub fn screen_span_at(text: &str, cell: usize, tabstop: usize) -> Option<(usize, usize)> {
    let mut screen: usize = 0;
    for grapheme in unicode::graphemes(text) {
        let width = unicode::cluster_width(grapheme.text(), screen, tabstop);
        let end = screen.saturating_add(width);
        if screen <= cell && cell < end {
            return Some((screen, end));
        }
        screen = end;
    }
    None
}

pub fn slice_screen(text: &str, from: usize, to: usize, tabstop: usize) -> String {
    let mut out = String::new();
    slice_screen_into(text, from, to, tabstop, &mut out);
    out
}

pub fn slice_screen_into(
    text: &str,
    from: usize,
    to: usize,
    tabstop: usize,
    out: &mut String,
) -> usize {
    out.clear();
    if from >= to {
        return 0;
    }
    let mut visible: usize = 0;
    let mut screen: usize = 0;
    for grapheme in unicode::graphemes(text) {
        let start = screen;
        let width = unicode::cluster_width(grapheme.text(), start, tabstop);
        let end = start.saturating_add(width);
        screen = end;
        if end <= from {
            continue;
        }
        if start >= to {
            break;
        }
        if grapheme.text() == "\t" || start < from {
            // A grapheme cut by the left edge can only be blank padding:
            // terminals have no way to draw half a wide glyph.
            let count = end.min(to).saturating_sub(start.max(from));
            push_spaces(out, count);
            visible = visible.saturating_add(count);
        } else if start >= from && end <= to {
            let rendered = unicode::render_cluster(grapheme.text(), start, tabstop);
            rendered.write_to(out);
            visible = visible.saturating_add(rendered.width());
        }
    }
    visible
}

fn push_spaces(out: &mut String, count: usize) {
    out.extend(std::iter::repeat_n(' ', count));
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";

    #[test]
    fn screen_col_expands_tabs() {
        assert_eq!(screen_col("\tx", 1, 8), 8);
        assert_eq!(screen_col("a\tb", 2, 8), 8);
        assert_eq!(screen_col("\tx", 2, 8), 9);
        assert_eq!(screen_col("\tx", 2, 4), 5);
    }

    #[test]
    fn screen_col_counts_wide_and_multibyte_cells() {
        assert_eq!(screen_col("界x", 1, 8), 2);
        assert_eq!(screen_col("é界x", 2, 8), 3);
        assert_eq!(screen_col("\té界x", 3, 8), 11);
    }

    #[test]
    fn screen_col_counts_grapheme_clusters() {
        assert_eq!(screen_col(FAMILY, 1, 8), 2);
        assert_eq!(screen_col(FAMILY, 7, 8), 2);
        assert_eq!(screen_col(&format!("a{FAMILY}b"), 8, 8), 3);
    }

    #[test]
    fn screen_len_counts_cells() {
        assert_eq!(screen_len("\tx", 8), 9);
        assert_eq!(screen_len("", 8), 0);
        assert_eq!(screen_len("éx", 8), 2);
        assert_eq!(screen_len(FAMILY, 8), 2);
    }

    #[test]
    fn slice_screen_keeps_full_line() {
        assert_eq!(slice_screen("\tx", 0, 20, 8), "        x");
        assert_eq!(slice_screen("abc", 0, 20, 8), "abc");
    }

    #[test]
    fn slice_screen_crops_tabs() {
        assert_eq!(slice_screen("\tx", 4, 20, 8), "    x");
        assert_eq!(slice_screen("\tx", 9, 20, 8), "");
        assert_eq!(slice_screen("a\tb", 1, 9, 8), "       b");
    }

    #[test]
    fn slice_screen_crops_chars() {
        assert_eq!(slice_screen("abcdef", 2, 4, 8), "cd");
        assert_eq!(slice_screen("abc", 2, 10, 8), "c");
        assert_eq!(slice_screen("abc", 5, 8, 8), "");
        assert_eq!(slice_screen("", 0, 1, 8), "");
    }

    #[test]
    fn finds_the_screen_span_containing_a_cell() {
        let line = format!("a{FAMILY}b");
        assert_eq!(screen_span_at(&line, 0, 8), Some((0, 1)));
        assert_eq!(screen_span_at(&line, 1, 8), Some((1, 3)));
        assert_eq!(screen_span_at(&line, 2, 8), Some((1, 3)));
        assert_eq!(screen_span_at(&line, 3, 8), Some((3, 4)));
        assert_eq!(screen_span_at(&line, 4, 8), None);
        assert_eq!(screen_span_at("\tx", 7, 8), Some((0, 8)));
    }

    #[test]
    fn screen_col_lays_out_keycaps_like_neovim() {
        let line = "1\u{fe0f}\u{20e3} 2\u{fe0f}\u{20e3}";
        assert_eq!(screen_col(line, 3, 8), 1);
        assert_eq!(screen_col(line, 4, 8), 2);
        assert_eq!(screen_len(line, 8), 3);
    }

    #[test]
    fn slice_screen_pads_a_wide_grapheme_cut_by_the_left_edge() {
        assert_eq!(slice_screen("中ab", 1, 3, 8), " a");
    }

    #[test]
    fn slice_screen_pads_a_cluster_cut_by_the_left_edge() {
        let line = format!("x{FAMILY}y");
        assert_eq!(slice_screen(&line, 2, 4, 8), " y");
    }

    #[test]
    fn slice_screen_keeps_clusters_intact() {
        let line = format!("a{FAMILY}b");
        assert_eq!(
            slice_screen(&line, 0, 3, 8),
            "a\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}"
        );
        assert_eq!(slice_screen(&line, 0, 2, 8), "a");
        assert_eq!(slice_screen(&line, 3, 4, 8), "b");
        assert_eq!(slice_screen(&line, 1, 2, 8), "");
    }

    #[test]
    fn slice_screen_into_reports_width_and_reuses_buffer() {
        let mut buffer = String::from("stale");
        let visible = slice_screen_into("\tx", 0, 20, 8, &mut buffer);
        assert_eq!(buffer, "        x");
        assert_eq!(visible, 9);
        let visible = slice_screen_into("a\tb", 1, 9, 8, &mut buffer);
        assert_eq!(buffer, "       b");
        assert_eq!(visible, 8);
        let visible = slice_screen_into("abc", 5, 8, 8, &mut buffer);
        assert!(buffer.is_empty());
        assert_eq!(visible, 0);
    }

    #[test]
    fn renders_control_characters_like_neovim() {
        assert_eq!(
            slice_screen("a\u{1b}[31mb\u{7f}\r", 0, 32, 8),
            "a^[[31mb^?^M"
        );
        assert_eq!(slice_screen("a\tb\u{9b}c", 0, 32, 8), "a       b<9b>c");
    }

    #[test]
    fn renders_nonprintable_and_soft_hyphen_cells_like_neovim() {
        assert_eq!(slice_screen("a\u{202e}b", 0, 32, 8), "a<202e>b");
        assert_eq!(slice_screen("a\u{200b}b", 0, 32, 8), "a<200b>b");
        assert_eq!(slice_screen("a\u{feff}b", 0, 32, 8), "a<feff>b");
        assert_eq!(slice_screen("co\u{ad}operate", 0, 32, 8), "co\u{ad}operate");
    }

    #[test]
    fn measures_conjuncts_from_the_first_character() {
        assert_eq!(screen_len("\u{915}\u{94d}\u{937}", 8), 1);
        assert_eq!(
            screen_len(
                "\u{915}\u{94d}\u{937}\u{924}\u{94d}\u{930}\u{93f}\u{92f}",
                8
            ),
            3
        );
    }
}
