use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use kawi_plugin::{Capability, NotifyOutcome, PluginError, PluginStatus, ScriptedHost};
use serde_json::Value;

use super::matcher;
use super::model::{Case, Step};
use super::responder::{self, ResponderControl};

pub const TIMEOUT: Duration = Duration::from_secs(10);
const LOG_TAIL: usize = 8;

pub struct CaseFailure {
    pub step: Option<usize>,
    pub action: Option<&'static str>,
    pub message: String,
    pub status: Option<PluginStatus>,
    pub logs: Vec<String>,
}

impl CaseFailure {
    pub(super) fn before_start(message: String) -> Self {
        Self {
            step: None,
            action: None,
            message,
            status: None,
            logs: Vec::new(),
        }
    }
}

pub(super) struct ActiveInvocation {
    pub(super) handle: String,
    pub(super) request: Option<u64>,
    pub(super) result: Option<Result<Value, PluginError>>,
}

pub(super) struct CaseRun {
    pub(super) host: ScriptedHost,
    pub(super) control: ResponderControl,
    pub(super) cursor: usize,
    pub(super) used_handles: BTreeSet<String>,
    pub(super) active: Option<ActiveInvocation>,
}

pub fn run_case(plugin_dir: &Path, case: Case) -> Result<(), CaseFailure> {
    let (responder, control) = responder::responder(case.replies);
    let mut builder = ScriptedHost::builder(plugin_dir.to_path_buf()).responder(responder);
    if !case.revoke.is_empty() {
        builder = builder.revoke(&case.revoke);
    }
    let host = builder
        .start()
        .map_err(|error| CaseFailure::before_start(error.to_string()))?;
    let mut run = CaseRun {
        host,
        control,
        cursor: 0,
        used_handles: BTreeSet::new(),
        active: None,
    };
    if let Err(error) = run.activate(&case.revoke) {
        return Err(run.failure(None, None, error));
    }
    for (index, step) in case.steps.into_iter().enumerate() {
        let label = step.action.label();
        if let Err(message) = run.execute_step(step) {
            return Err(run.failure(Some(index), Some(label), message));
        }
    }
    if let Err(message) = run.finish_case() {
        return Err(run.failure(None, None, message));
    }
    Ok(())
}

impl CaseRun {
    fn activate(&mut self, revoked: &[Capability]) -> Result<(), String> {
        if !revoked.is_empty() {
            self.host.set_grants(&grantable(&[]));
        }
        self.host
            .activate()
            .map_err(|error| format!("activation failed: {error}"))?;
        self.host
            .wait_until_idle(TIMEOUT)
            .map_err(|error| format!("activation failed: worker did not become idle: {error}"))?;
        match self.host.status() {
            Some(PluginStatus::Ready) => {
                if !revoked.is_empty() {
                    self.host.set_grants(&grantable(revoked));
                }
                Ok(())
            }
            Some(status) => Err(format!("activation failed: plugin status {status:?}")),
            None => Err("activation failed: plugin status unavailable".to_string()),
        }
    }

    fn execute_step(&mut self, step: Step) -> Result<(), String> {
        let Step { action, requests } = step;
        self.execute_action(action)?;
        self.check_step_requests(requests)
    }

    fn check_step_requests(
        &mut self,
        requests: Option<super::model::RequestAssertion>,
    ) -> Result<(), String> {
        let observation = self.host.observation();
        let new_records = observation
            .host_requests
            .get(self.cursor..)
            .unwrap_or(&[])
            .to_vec();
        self.cursor = observation.host_requests.len();
        let paths = self.host.paths();
        if let Some(assertion) = requests {
            return matcher::check_requests(&assertion, &new_records, &paths);
        }
        if let Some(record) = new_records
            .iter()
            .find(|record| !record.automatic && record.unexpected)
        {
            return Err(format!("unexpected host request: {}", record.method));
        }
        Ok(())
    }

    fn finish_case(&mut self) -> Result<(), String> {
        if let Some(active) = self.active.as_ref() {
            return Err(format!(
                "unfinished invocation handle {} (finish it or release its hold before the case ends)",
                active.handle
            ));
        }
        self.host
            .wait_until_idle(TIMEOUT)
            .map_err(|error| format!("end of case: worker did not become idle: {error}"))?;
        self.check_trailing_requests()?;
        self.check_leftovers()
    }

    fn check_trailing_requests(&mut self) -> Result<(), String> {
        let observation = self.host.observation();
        let new_records = observation.host_requests.get(self.cursor..).unwrap_or(&[]);
        self.cursor = observation.host_requests.len();
        if let Some(record) = new_records
            .iter()
            .find(|record| !record.automatic && record.unexpected)
        {
            return Err(format!(
                "end of case: unexpected host request: {} {}",
                record.method, record.params
            ));
        }
        Ok(())
    }

    fn check_leftovers(&self) -> Result<(), String> {
        let holds = self.control.leftover_holds();
        if !holds.is_empty() {
            return Err(format!(
                "end of case: unreleased hold(s): {}",
                holds.join(", ")
            ));
        }
        let replies = self.control.leftover_replies();
        if !replies.is_empty() {
            let described = replies
                .iter()
                .map(|(method, count)| format!("{method} ({count})"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!("end of case: unused scripted replies: {described}"));
        }
        let jobs = self.host.leftover_job_events();
        if !jobs.is_empty() {
            let described = jobs
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "end of case: unconsumed job events for job(s): {described}"
            ));
        }
        Ok(())
    }

    fn failure(
        &self,
        step: Option<usize>,
        action: Option<&'static str>,
        message: String,
    ) -> CaseFailure {
        let observation = self.host.observation();
        let logs = observation
            .logs
            .iter()
            .rev()
            .take(LOG_TAIL)
            .rev()
            .cloned()
            .collect();
        CaseFailure {
            step: step.map(|index| index + 1),
            action,
            message,
            status: self.host.status(),
            logs,
        }
    }
}

pub(super) fn notify_outcome_label(outcome: NotifyOutcome) -> &'static str {
    match outcome {
        NotifyOutcome::Queued => "Queued",
        NotifyOutcome::NotRunning => "NotRunning",
        NotifyOutcome::NotSubscribed => "NotSubscribed",
        NotifyOutcome::Denied => "Denied",
        NotifyOutcome::Overflow => "Overflow",
    }
}

fn grantable(revoked: &[Capability]) -> Vec<Capability> {
    Capability::ALL
        .iter()
        .copied()
        .filter(|capability| *capability != Capability::NetConnect && !revoked.contains(capability))
        .collect()
}
