use kawi_plugin_sdk::{editor_read, editor_signs};

use crate::baseline::BaselineCache;
use crate::diff::{diff_lines, split_buffer_lines};
use crate::errors::is_denied;
use crate::git::process::{ActiveJob, Poll, StartFailure};
use crate::refresh::{Action, Baseline, Session};
use crate::signs::{map_hunks, untracked, MappedSign};
use crate::state::TrackedState;

const WORKSPACE: &str = "$WORKSPACE";

pub struct ActiveRun {
    pub session: Session,
    pub job: ActiveJob,
}

pub fn refresh(state: &mut TrackedState, run: &mut Option<ActiveRun>) {
    let Ok(first) = editor_read::get_state(false) else {
        return;
    };
    state.set_active(first.buffer);
    let buffer = first.buffer;
    let revision = first.revision;
    cancel(run);
    let Ok((session, spec)) = Session::begin(&first) else {
        clear(buffer, revision);
        return;
    };
    match ActiveJob::start(WORKSPACE, &spec) {
        Ok(job) => *run = Some(ActiveRun { session, job }),
        Err(StartFailure::Denied) => {}
        Err(StartFailure::Failed) => clear(buffer, revision),
    }
}

pub fn handle_job(cache: &mut BaselineCache, run: &mut Option<ActiveRun>, job: u64) {
    let Some(active) = run.as_mut() else {
        return;
    };
    if active.job.id() != job {
        return;
    }
    match active.job.poll() {
        Poll::Pending => {}
        Poll::Denied => *run = None,
        Poll::Failed => {
            let buffer = active.session.buffer();
            let revision = active.session.revision();
            *run = None;
            clear(buffer, revision);
        }
        Poll::Done(output) => {
            let buffer = active.session.buffer();
            let revision = active.session.revision();
            let action = active.session.advance(output, cache);
            handle_action(action, buffer, revision, run);
        }
    }
}

fn handle_action(action: Action, buffer: u64, revision: u64, run: &mut Option<ActiveRun>) {
    match action {
        Action::Run(spec) => match ActiveJob::start(WORKSPACE, &spec) {
            Ok(job) => {
                if let Some(active) = run.as_mut() {
                    active.job = job;
                }
            }
            Err(StartFailure::Denied) => *run = None,
            Err(StartFailure::Failed) => {
                *run = None;
                clear(buffer, revision);
            }
        },
        Action::Clear => {
            *run = None;
            clear(buffer, revision);
        }
        Action::Ready(baseline) => {
            let Some(active) = run.take() else {
                return;
            };
            finish(active.session, baseline);
        }
    }
}

fn finish(session: Session, baseline: Baseline) {
    let buffer = session.buffer();
    let revision = session.revision();
    let second = match editor_read::get_state(true) {
        Ok(state) => state,
        Err(error) if is_denied(&error) => return,
        Err(_) => {
            clear(buffer, revision);
            return;
        }
    };
    if !session.matches(&second) {
        return;
    }
    let Some(text) = second.text.as_deref() else {
        clear(buffer, revision);
        return;
    };
    let Some(signs) = compute_signs(&baseline, text) else {
        clear(buffer, revision);
        return;
    };
    publish(buffer, revision, &signs);
}

pub fn cancel(run: &mut Option<ActiveRun>) {
    if let Some(active) = run.take() {
        active.job.kill();
    }
}

pub fn cancel_buffer(run: &mut Option<ActiveRun>, buffer: u64) {
    if run
        .as_ref()
        .is_some_and(|active| active.session.buffer() == buffer)
    {
        cancel(run);
    }
}

fn compute_signs(baseline: &Baseline, text: &str) -> Option<Vec<MappedSign>> {
    let buffer = split_buffer_lines(text).ok()?;
    match baseline {
        Baseline::Untracked => untracked(buffer.len()).ok(),
        Baseline::Tracked(lines) => {
            let baseline: Vec<&str> = lines.iter().map(String::as_str).collect();
            let hunks = diff_lines(&baseline, &buffer).ok()?;
            map_hunks(&hunks, buffer.len()).ok()
        }
    }
}

fn publish(buffer: u64, revision: u64, signs: &[MappedSign]) {
    let signs: Vec<editor_signs::Sign> = signs
        .iter()
        .map(|sign| editor_signs::Sign {
            line: sign.line as u32,
            text: sign.kind.glyph().to_string(),
            group: sign.kind.group().to_string(),
        })
        .collect();
    let _ = editor_signs::set(buffer, revision, &signs);
}

fn clear(buffer: u64, revision: u64) {
    let _ = editor_signs::set(buffer, revision, &[]);
}
