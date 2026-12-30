use crate::corpus::SAMPLE_FIRST_LINE;

const EDITING_LINES: usize = 256;
const EDITING_COLUMNS: usize = 80;
const IN_FLIGHT_LINES: usize = 49_800;
const IN_FLIGHT_COLUMNS: usize = 83;
const IN_FLIGHT_BYTES: usize = IN_FLIGHT_LINES * (IN_FLIGHT_COLUMNS + 1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workload {
    Editing,
    InFlight,
}

impl Workload {
    pub fn label(self) -> &'static str {
        match self {
            Self::Editing => "editing",
            Self::InFlight => "in-flight",
        }
    }

    pub fn fixture_text(self) -> String {
        match self {
            Self::Editing => build_fixture(EDITING_LINES, EDITING_COLUMNS),
            Self::InFlight => build_fixture(IN_FLIGHT_LINES, IN_FLIGHT_COLUMNS),
        }
    }
}

fn build_fixture(lines: usize, columns: usize) -> String {
    let mut text = String::with_capacity(lines * (columns + 1));
    push_padded_line(&mut text, SAMPLE_FIRST_LINE, columns);
    for row in 1..lines {
        let prefix = format!("line {row:05} ");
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

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT_LIMIT: usize = 4 * 1024 * 1024;
    const LINE_LIMIT: usize = 50_000;

    #[test]
    fn fixtures_repeat_deterministically() {
        for workload in [Workload::Editing, Workload::InFlight] {
            assert_eq!(workload.fixture_text(), workload.fixture_text());
        }
    }

    #[test]
    fn editing_fixture_has_one_marker_line_and_eighty_column_fillers() {
        let text = Workload::Editing.fixture_text();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), EDITING_LINES);
        assert!(lines[0].starts_with(SAMPLE_FIRST_LINE));
        assert!(lines.iter().all(|line| line.len() == EDITING_COLUMNS));
    }

    #[test]
    fn in_flight_fixture_nears_the_text_limit_within_the_line_limit() {
        let text = Workload::InFlight.fixture_text();
        assert_eq!(text.len(), IN_FLIGHT_BYTES);
        assert!(text.len() < TEXT_LIMIT);
        assert!(text.len() * 100 >= TEXT_LIMIT * 99);
        assert!(text.lines().count() <= LINE_LIMIT);
    }

    #[test]
    fn in_flight_fixture_has_one_marker_line_and_eighty_three_column_fillers() {
        let text = Workload::InFlight.fixture_text();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), IN_FLIGHT_LINES);
        assert!(lines[0].starts_with(SAMPLE_FIRST_LINE));
        assert!(lines.iter().all(|line| line.len() == IN_FLIGHT_COLUMNS));
    }
}
