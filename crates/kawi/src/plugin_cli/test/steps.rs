use kawi_plugin::{InvocationContext, NotifyOutcome, PluginError, ProcessJobEvent};
use serde_json::Value;

use super::case::{notify_outcome_label, ActiveInvocation, CaseRun, TIMEOUT};
use super::matcher;
use super::model::{Action, Callback, ResultExpect};
use super::paths;

impl CaseRun {
    pub(super) fn execute_action(&mut self, action: Action) -> Result<(), String> {
        match action {
            Action::Start {
                command,
                handle,
                args,
            } => self.start(command, handle, args),
            Action::Finish { handle, expect } => self.finish(handle, expect),
            Action::Invoke {
                command,
                args,
                expect,
            } => self.invoke(command, args, expect),
            Action::Release(name) => self.release(name),
            Action::Job { job, event } => self.job(job, event),
            Action::Event {
                event,
                payload,
                expect,
            } => self.event(event, payload, expect),
            Action::Callback { callback, expect } => self.callback(callback, expect),
        }
    }

    fn start(&mut self, command: String, handle: String, args: Value) -> Result<(), String> {
        if let Some(active) = self.active.as_ref() {
            return Err(format!(
                "cannot start {handle} while invocation handle {} is active",
                active.handle
            ));
        }
        if !self.used_handles.insert(handle.clone()) {
            return Err(format!("duplicate invocation handle: {handle}"));
        }
        let args = paths::resolve_value(&args, &self.host.paths());
        match self
            .host
            .start_invocation(&command, args, InvocationContext::redacted())
        {
            Err(error) => {
                self.active = Some(ActiveInvocation {
                    handle,
                    request: None,
                    result: Some(Err(error)),
                });
                Ok(())
            }
            Ok(request) => {
                let result = match self.host.wait_until_settled(request, TIMEOUT) {
                    kawi_plugin::SettleOutcome::Finished(result) => Some(result),
                    kawi_plugin::SettleOutcome::Waiting => None,
                    kawi_plugin::SettleOutcome::TimedOut => {
                        return Err(format!(
                            "start for handle {handle} did not settle within {}s",
                            TIMEOUT.as_secs()
                        ))
                    }
                };
                self.active = Some(ActiveInvocation {
                    handle,
                    request: Some(request),
                    result,
                });
                Ok(())
            }
        }
    }

    fn finish(&mut self, handle: String, expect: ResultExpect) -> Result<(), String> {
        let Some(active) = self.active.as_ref() else {
            return Err(format!("no active invocation for handle: {handle}"));
        };
        if active.handle != handle {
            return Err(format!(
                "handle mismatch: active handle is {}, got {handle}",
                active.handle
            ));
        }
        let Some(active) = self.active.take() else {
            return Err(format!("no active invocation for handle: {handle}"));
        };
        let result = match active.result {
            Some(result) => result,
            None => self.settle_active(active.request, &handle)?,
        };
        let paths = self.host.paths();
        matcher::check_result(&expect, &result, &paths)
    }

    fn settle_active(
        &self,
        request: Option<u64>,
        handle: &str,
    ) -> Result<Result<Value, PluginError>, String> {
        let Some(request) = request else {
            return Err(format!("invocation handle {handle} has no request"));
        };
        match self.host.wait_until_settled(request, TIMEOUT) {
            kawi_plugin::SettleOutcome::Finished(result) => Ok(result),
            kawi_plugin::SettleOutcome::Waiting => Err(format!(
                "invocation handle {handle} is still waiting; release its held request before finish"
            )),
            kawi_plugin::SettleOutcome::TimedOut => Err(format!(
                "invocation handle {handle} did not finish within {}s",
                TIMEOUT.as_secs()
            )),
        }
    }

    fn invoke(&mut self, command: String, args: Value, expect: ResultExpect) -> Result<(), String> {
        if let Some(active) = self.active.as_ref() {
            return Err(format!(
                "cannot invoke while invocation handle {} is active",
                active.handle
            ));
        }
        let paths = self.host.paths();
        let args = paths::resolve_value(&args, &paths);
        let actual = match self
            .host
            .start_invocation(&command, args, InvocationContext::redacted())
        {
            Err(error) => Err(error),
            Ok(request) => match self.host.wait_until_settled(request, TIMEOUT) {
                kawi_plugin::SettleOutcome::Finished(result) => result,
                kawi_plugin::SettleOutcome::Waiting => return Err(
                    "invoke reached a waiting state; use start and finish to release held requests"
                        .to_string(),
                ),
                kawi_plugin::SettleOutcome::TimedOut => {
                    return Err(format!(
                        "invoke did not finish within {}s",
                        TIMEOUT.as_secs()
                    ))
                }
            },
        };
        matcher::check_result(&expect, &actual, &paths)
    }

    fn release(&mut self, name: String) -> Result<(), String> {
        self.control.check_release(&name)?;
        if !self.host.release_named_pending(&name) {
            return Err(format!("hold is not pending: {name}"));
        }
        self.control.mark_released(&name)?;
        self.settle_running()
    }

    fn job(&mut self, job: u64, event: ProcessJobEvent) -> Result<(), String> {
        let event = serde_json::to_value(&event)
            .map_err(|error| format!("cannot encode job event: {error}"))?;
        self.host
            .push_job_events(job, vec![event])
            .map_err(|error| format!("cannot push job event: {error}"))?;
        self.settle_running()
    }

    fn settle_running(&mut self) -> Result<(), String> {
        let Some(active) = self.active.as_ref() else {
            return Ok(());
        };
        if active.result.is_some() {
            return Ok(());
        }
        let handle = active.handle.clone();
        let Some(request) = active.request else {
            return Err(format!("invocation handle {handle} has no request"));
        };
        match self.host.wait_until_settled(request, TIMEOUT) {
            kawi_plugin::SettleOutcome::Finished(result) => {
                if let Some(active) = self.active.as_mut() {
                    active.result = Some(result);
                }
                Ok(())
            }
            kawi_plugin::SettleOutcome::Waiting => Ok(()),
            kawi_plugin::SettleOutcome::TimedOut => Err(format!(
                "invocation handle {handle} did not settle within {}s",
                TIMEOUT.as_secs()
            )),
        }
    }

    fn event(
        &mut self,
        event: String,
        payload: Value,
        expect: NotifyOutcome,
    ) -> Result<(), String> {
        self.ensure_no_active("deliver an event")?;
        let payload = paths::resolve_value(&payload, &self.host.paths());
        let outcome = self.host.notify(&event, payload);
        self.check_delivery(outcome, expect)
    }

    fn callback(&mut self, callback: Callback, expect: NotifyOutcome) -> Result<(), String> {
        self.ensure_no_active("deliver a callback")?;
        let paths = self.host.paths();
        let outcome = match callback {
            Callback::Autocmd {
                registration,
                event,
                payload,
            } => {
                let payload = paths::resolve_value(&payload, &paths);
                self.host.callback(registration, &event, payload)
            }
            Callback::Timer { timer, payload } => {
                let payload = payload.map(|text| paths::resolve_string(&text, &paths));
                self.host.timer_callback(timer, payload)
            }
            Callback::ProcessJob { job } => self.host.notify_job_ready(job),
        };
        self.check_delivery(outcome, expect)
    }

    fn ensure_no_active(&self, purpose: &str) -> Result<(), String> {
        match self.active.as_ref() {
            Some(active) => Err(format!(
                "cannot {purpose} while invocation handle {} is active",
                active.handle
            )),
            None => Ok(()),
        }
    }

    fn check_delivery(
        &self,
        outcome: Result<NotifyOutcome, PluginError>,
        expect: NotifyOutcome,
    ) -> Result<(), String> {
        let outcome = outcome.map_err(|error| format!("delivery failed: {error}"))?;
        if outcome == NotifyOutcome::Queued {
            self.host
                .wait_until_idle(TIMEOUT)
                .map_err(|error| format!("queued delivery did not finish: {error}"))?;
        }
        if outcome != expect {
            return Err(format!(
                "expected delivery {}, got {}",
                notify_outcome_label(expect),
                notify_outcome_label(outcome)
            ));
        }
        Ok(())
    }
}
