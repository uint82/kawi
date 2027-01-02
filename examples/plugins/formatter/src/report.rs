use kawi_plugin_sdk::process_jobs::JobState;

pub const START_DENIED: &str = "Formatter: rustfmt is not permitted";
pub const START_FAILED: &str = "Formatter: rustfmt could not start";
pub const INPUT_FAILED: &str = "Formatter: the input could not be sent";
pub const APPLY_FAILED: &str = "Formatter: the buffer was not changed";
pub const BUFFER_CHANGED: &str = "Formatter: the buffer changed while formatting";
pub const SAVE_FAILED: &str = "Formatter: the edit was applied but the file was not saved";
pub const OUTPUT_LIMIT: &str = "Formatter: rustfmt output exceeded the output limit";
pub const PROCESS_FAILED: &str = "Formatter: rustfmt failed";
pub const MAX_MESSAGE_BYTES: usize = 1024;

pub fn timeout(timeout_ms: u32) -> String {
    format!("Formatter: rustfmt timed out after {timeout_ms} ms")
}

pub fn exit_failure(
    state: JobState,
    exit_code: Option<i32>,
    signal: Option<i32>,
    stderr: &str,
) -> String {
    let head = exit_head(state, exit_code, signal);
    match stderr_summary(stderr) {
        Some(line) => bound(format!("{head}: {line}")),
        None => bound(head),
    }
}

fn exit_head(state: JobState, exit_code: Option<i32>, signal: Option<i32>) -> String {
    if let Some(signal) = signal {
        return format!("Formatter: rustfmt was terminated by signal {signal}");
    }
    match (state, exit_code) {
        (JobState::Exited, Some(code)) => {
            format!("Formatter: rustfmt exited with status {code}")
        }
        (JobState::Exited, None) => "Formatter: rustfmt exited without a status".to_string(),
        (JobState::Killed, _) => "Formatter: rustfmt was killed".to_string(),
        (JobState::Failed | JobState::Running, _) => PROCESS_FAILED.to_string(),
    }
}

fn stderr_summary(stderr: &str) -> Option<String> {
    stderr.split('\n').find_map(|line| {
        let cleaned: String = line
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        let trimmed = cleaned.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

fn bound(mut message: String) -> String {
    if message.len() <= MAX_MESSAGE_BYTES {
        return message;
    }
    let mut end = MAX_MESSAGE_BYTES;
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    message
}
