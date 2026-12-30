const FILLER_LINE_PREFIX: &str = "line ";
const FILLER_ROW_WIDTH: usize = 5;

pub fn build_fixture(lines: usize, columns: usize, leading: &[&str]) -> String {
    let mut text = String::with_capacity(lines * (columns + 1));
    for line in leading {
        push_padded_line(&mut text, line, columns);
    }
    for row in leading.len()..lines {
        let prefix = format!("{FILLER_LINE_PREFIX}{row:0FILLER_ROW_WIDTH$} ");
        push_padded_line(&mut text, &prefix, columns);
    }
    text
}

fn push_padded_line(text: &mut String, prefix: &str, columns: usize) {
    text.push_str(prefix);
    text.extend(std::iter::repeat_n(
        'x',
        columns.saturating_sub(prefix.len()),
    ));
    text.push('\n');
}
