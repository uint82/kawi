use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Context, Result};

use super::fixture;
use super::shim;
use crate::corpus::IsolatedApp;
use crate::measure;
use crate::metrics::STALE_CANCEL_LIMIT;
use crate::session::Session;

const PLUGIN_NAME: &str = fixture::PLUGIN_NAME;
const CANCEL_TIMEOUT_MS: u64 = 400;
const START_TIMEOUT: Duration = Duration::from_secs(5);
const KILL_TIMEOUT: Duration = Duration::from_secs(1);
const TIMEOUT_MARGIN: Duration = Duration::from_millis(150);
const SETTLE: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug)]
pub struct CancelMetrics {
    pub edit: Duration,
    pub close: Duration,
    pub switch: Duration,
    pub replace: Duration,
}

impl CancelMetrics {
    pub fn assert_within_limit(self) -> Result<()> {
        for (label, elapsed) in [
            ("edit", self.edit),
            ("close", self.close),
            ("switch", self.switch),
            ("replace", self.replace),
        ] {
            ensure!(
                elapsed <= STALE_CANCEL_LIMIT,
                "{label} cancellation took {:.3}ms, limit {:.3}ms",
                crate::metrics::millis(elapsed),
                crate::metrics::millis(STALE_CANCEL_LIMIT)
            );
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Cancellation {
    Edit,
    Close,
    Switch,
    Replace,
}

impl Cancellation {
    fn label(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Close => "close",
            Self::Switch => "switch",
            Self::Replace => "replace",
        }
    }
}

pub fn measure_all() -> Result<CancelMetrics> {
    Ok(CancelMetrics {
        edit: measure_path(Cancellation::Edit)?,
        close: measure_path(Cancellation::Close)?,
        switch: measure_path(Cancellation::Switch)?,
        replace: measure_path(Cancellation::Replace)?,
    })
}

fn measure_path(cancellation: Cancellation) -> Result<Duration> {
    let label = cancellation.label();
    let app = IsolatedApp::new(&format!("formatter-cancel-{label}"))?;
    let workspace = fixture::fresh_workspace(&app);
    let sample = fixture::prepare(&workspace, &fixture::large_source())?;
    fixture::add_other_file(&workspace)?;
    fixture::write_settings(&app, false, CANCEL_TIMEOUT_MS)?;
    app.install_example(PLUGIN_NAME)?;
    let shim_dir = shim::install(&app, &workspace, false)?;
    let script = shim::script_path(&shim_dir);
    let command = fixture::command(&app, &sample, None, Some(&shim_dir));
    let mut session = Session::spawn(command)?;
    measure::await_startup(&mut session)?;
    measure::poll_plugin_ready(&mut session, PLUGIN_NAME)?;
    let _fifo = shim::open_fifo(&workspace)?;
    shim::ensure_clear(&script)?;
    let start = session
        .send(fixture::FORMAT_COMMAND)
        .context("failed to start cancellable format")?;
    let pid = shim::wait_started(&script, &[], START_TIMEOUT)?;
    shim::wait_ready(&script, START_TIMEOUT)?;
    session.settle(SETTLE)?;
    let last = session.last()?;
    ensure!(
        crate::screen::has_normal_mode(last) && last.contains(fixture::LARGE_FIRST_LINE),
        "formatter command did not return to normal mode before cancellation\n{}",
        last.screen_text()
    );
    ensure!(
        shim::is_alive(pid),
        "{label} cancellation started after the job was already gone"
    );
    let elapsed = trigger(&mut session, &script, cancellation, pid)?;
    ensure!(
        elapsed <= STALE_CANCEL_LIMIT,
        "{label} cancellation took {:.3}ms, limit {:.3}ms",
        crate::metrics::millis(elapsed),
        crate::metrics::millis(STALE_CANCEL_LIMIT)
    );
    let deadline = start + Duration::from_millis(CANCEL_TIMEOUT_MS) + TIMEOUT_MARGIN;
    shim::observe_no_timeout(&mut session, deadline)?;
    measure::quit(&mut session)?;
    shim::ensure_clear(&script)?;
    Ok(elapsed)
}

fn trigger(
    session: &mut Session,
    script: &Path,
    cancellation: Cancellation,
    pid: u32,
) -> Result<Duration> {
    let action_sent = match cancellation {
        Cancellation::Edit => session.send(fixture::EDIT_ACTION)?,
        Cancellation::Close => session.send(fixture::CLOSE_COMMAND)?,
        Cancellation::Switch => session.send(fixture::SWITCH_COMMAND)?,
        Cancellation::Replace => {
            shim::clear_ready(script)?;
            session.send(fixture::FORMAT_COMMAND)?
        }
    };
    let elapsed = shim::wait_dead(action_sent, pid, KILL_TIMEOUT)?;
    if matches!(cancellation, Cancellation::Replace) {
        let replacement = shim::wait_started(script, &[pid], START_TIMEOUT)?;
        shim::wait_ready(script, START_TIMEOUT)?;
        session.settle(SETTLE)?;
        ensure!(
            shim::is_alive(replacement),
            "replacement formatter job was not active before cleanup"
        );
        session
            .send(fixture::EDIT_ACTION)
            .context("failed to cancel replacement formatter job")?;
        shim::wait_none(script, KILL_TIMEOUT)?;
    }
    Ok(elapsed)
}
