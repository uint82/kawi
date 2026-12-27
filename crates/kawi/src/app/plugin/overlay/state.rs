use std::collections::{BTreeMap, HashMap, VecDeque};

use kawi_plugin::{
    sanitize, OverlayAnchor, OverlayCloseReason, OverlayEvent, OverlayLine, OverlayOpenParams,
    OverlayUpdateParams, RpcError, MAX_OVERLAY_EVENTS, OVERLAY_NOT_FOUND, UI_BUSY,
};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct PluginOverlays {
    active: Vec<ActiveOverlay>,
    events: VecDeque<QueuedEvent>,
    waiters: HashMap<u64, OverlayWaiter>,
}

struct ActiveOverlay {
    id: u64,
    plugin: String,
    title: String,
    status: String,
    anchor: OverlayAnchor,
    width: Option<u32>,
    height: Option<u32>,
    focus: bool,
    selected: Option<usize>,
    scroll: usize,
    lines: Vec<OverlayLine>,
}

impl ActiveOverlay {
    fn apply(&mut self, params: OverlayUpdateParams) {
        if let Some(title) = params.title {
            self.title = sanitize(&title);
        }
        if let Some(status) = params.status {
            self.status = sanitize(&status);
        }
        if let Some(anchor) = params.anchor {
            self.anchor = anchor;
        }
        if let Some(width) = params.width {
            self.width = Some(width);
        }
        if let Some(height) = params.height {
            self.height = Some(height);
        }
        if let Some(focus) = params.focus {
            self.focus = focus;
        }
        if let Some(selected) = params.selected {
            self.selected = Some(selected as usize);
        }
        if let Some(scroll) = params.scroll {
            self.scroll = scroll as usize;
        }
        if let Some(lines) = params.lines {
            self.lines = sanitize_lines(lines);
        }
    }

    fn bytes(&self) -> usize {
        self.title.len()
            + self.status.len()
            + self
                .lines
                .iter()
                .flat_map(|line| &line.spans)
                .map(|span| span.text.len())
                .sum::<usize>()
    }

    fn view(&self) -> OverlayView<'_> {
        OverlayView {
            id: self.id,
            title: &self.title,
            status: &self.status,
            anchor: self.anchor,
            width: self.width,
            height: self.height,
            focus: self.focus,
            selected: self.selected,
            scroll: self.scroll,
            lines: &self.lines,
        }
    }
}

pub(crate) struct OverlayWaiter {
    pub(crate) plugin: String,
    pub(crate) request: Value,
}

struct QueuedEvent {
    plugin: String,
    overlay: u64,
    event: OverlayEvent,
}

impl QueuedEvent {
    fn bytes(&self) -> usize {
        let payload = match &self.event {
            OverlayEvent::Key(key) => {
                key.text.as_ref().map_or(0, String::len)
                    + match &key.key {
                        kawi_plugin::Key::Other(value) => value.len(),
                        _ => 0,
                    }
            }
            OverlayEvent::Paste(text) => text.len(),
            OverlayEvent::Closed(_) => 0,
        };
        self.plugin.len() + payload
    }
}

pub(crate) struct OverlayView<'a> {
    pub(crate) id: u64,
    pub(crate) title: &'a str,
    pub(crate) status: &'a str,
    pub(crate) anchor: OverlayAnchor,
    pub(crate) width: Option<u32>,
    pub(crate) height: Option<u32>,
    pub(crate) focus: bool,
    pub(crate) selected: Option<usize>,
    pub(crate) scroll: usize,
    pub(crate) lines: &'a [OverlayLine],
}

pub(crate) struct WaitOutcome {
    pub(crate) event: OverlayEvent,
    pub(crate) released: bool,
}

pub(crate) struct OverlayEffect {
    pub(crate) response: Option<(OverlayWaiter, OverlayEvent)>,
    pub(crate) released: Vec<u64>,
}

impl PluginOverlays {
    pub(crate) fn open_with_id(&mut self, plugin: &str, params: OverlayOpenParams, id: u64) {
        self.active.push(ActiveOverlay {
            id,
            plugin: plugin.to_string(),
            title: sanitize(&params.title),
            status: params.status.as_deref().map(sanitize).unwrap_or_default(),
            anchor: params.anchor,
            width: params.width,
            height: params.height,
            focus: params.focus,
            selected: params.selected.map(|value| value as usize),
            scroll: params.scroll.unwrap_or(0) as usize,
            lines: sanitize_lines(params.lines),
        });
    }

    pub(crate) fn validate_active(&self, plugin: &str, id: u64) -> Result<(), RpcError> {
        self.entry(plugin, id).map(|_| ())
    }

    pub(crate) fn update(
        &mut self,
        plugin: &str,
        params: OverlayUpdateParams,
    ) -> Result<(), RpcError> {
        self.entry_mut(plugin, params.overlay)?.apply(params);
        Ok(())
    }

    pub(crate) fn close(&mut self, plugin: &str, id: u64) -> Result<OverlayEffect, RpcError> {
        self.entry(plugin, id)?;
        Ok(self.close_active(id, OverlayCloseReason::Plugin))
    }

    pub(crate) fn close_active(&mut self, id: u64, reason: OverlayCloseReason) -> OverlayEffect {
        let Some(index) = self.active.iter().position(|overlay| overlay.id == id) else {
            return OverlayEffect {
                response: None,
                released: Vec::new(),
            };
        };
        let active = self.active.remove(index);
        self.events.retain(|event| event.overlay != id);
        let event = OverlayEvent::Closed(reason);
        if let Some(waiter) = self.waiters.remove(&id) {
            if waiter.plugin == active.plugin {
                return OverlayEffect {
                    response: Some((waiter, event)),
                    released: vec![id],
                };
            }
            self.waiters.insert(id, waiter);
        }
        let released = self.push_event(active.plugin, id, event);
        OverlayEffect {
            response: None,
            released,
        }
    }

    pub(crate) fn wait(
        &mut self,
        plugin: &str,
        request: Value,
        id: u64,
    ) -> Result<Option<WaitOutcome>, RpcError> {
        if let Some(event) = self.pop_event(plugin, id) {
            let released = matches!(event, OverlayEvent::Closed(_));
            return Ok(Some(WaitOutcome { event, released }));
        }
        if self.entry(plugin, id).is_err() {
            return Err(overlay_not_found());
        }
        if self.waiters.contains_key(&id) {
            return Err(RpcError::new(
                UI_BUSY,
                "a plugin overlay wait is already active",
            ));
        }
        self.waiters.insert(
            id,
            OverlayWaiter {
                plugin: plugin.to_string(),
                request,
            },
        );
        Ok(None)
    }

    pub(crate) fn emit(&mut self, id: u64, event: OverlayEvent) -> OverlayEffect {
        let Some(active) = self.active.iter().find(|overlay| overlay.id == id) else {
            return OverlayEffect {
                response: None,
                released: Vec::new(),
            };
        };
        if self.waiters.contains_key(&id) {
            return OverlayEffect {
                response: self.waiters.remove(&id).map(|waiter| (waiter, event)),
                released: Vec::new(),
            };
        }
        let released = self.push_event(active.plugin.clone(), id, event);
        OverlayEffect {
            response: None,
            released,
        }
    }

    pub(crate) fn remove_plugin(&mut self, plugin: &str) -> Vec<OverlayWaiter> {
        self.active.retain(|overlay| overlay.plugin != plugin);
        self.events.retain(|event| event.plugin != plugin);
        let ids: Vec<u64> = self
            .waiters
            .iter()
            .filter(|(_, waiter)| waiter.plugin == plugin)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter()
            .filter_map(|id| self.waiters.remove(&id))
            .collect()
    }

    pub(crate) fn has_overlay(&self) -> bool {
        !self.active.is_empty()
    }

    pub(crate) fn bytes_by_plugin(&self) -> BTreeMap<String, usize> {
        let mut bytes = BTreeMap::new();
        for overlay in &self.active {
            *bytes.entry(overlay.plugin.clone()).or_default() += overlay.bytes();
        }
        for event in &self.events {
            *bytes.entry(event.plugin.clone()).or_default() += event.bytes();
        }
        bytes
    }

    pub(crate) fn view(&self) -> Option<OverlayView<'_>> {
        self.active.last().map(ActiveOverlay::view)
    }

    pub(crate) fn view_for(&self, plugin: &str, id: u64) -> Option<OverlayView<'_>> {
        self.entry(plugin, id).ok().map(ActiveOverlay::view)
    }

    #[cfg(test)]
    pub(crate) fn views(&self) -> impl Iterator<Item = OverlayView<'_>> {
        self.active.iter().map(ActiveOverlay::view)
    }

    fn push_event(&mut self, plugin: String, overlay: u64, event: OverlayEvent) -> Vec<u64> {
        let mut released = Vec::new();
        if self.events.len() >= MAX_OVERLAY_EVENTS {
            if let Some(evicted) = self.events.pop_front() {
                if !self
                    .active
                    .iter()
                    .any(|active| active.id == evicted.overlay)
                {
                    released.push(evicted.overlay);
                }
            }
        }
        self.events.push_back(QueuedEvent {
            plugin,
            overlay,
            event,
        });
        released
    }

    fn pop_event(&mut self, plugin: &str, id: u64) -> Option<OverlayEvent> {
        let index = self
            .events
            .iter()
            .position(|event| event.overlay == id && event.plugin == plugin)?;
        self.events.remove(index).map(|event| event.event)
    }

    fn entry(&self, plugin: &str, id: u64) -> Result<&ActiveOverlay, RpcError> {
        self.active
            .iter()
            .find(|overlay| overlay.id == id && overlay.plugin == plugin)
            .ok_or_else(overlay_not_found)
    }

    fn entry_mut(&mut self, plugin: &str, id: u64) -> Result<&mut ActiveOverlay, RpcError> {
        self.active
            .iter_mut()
            .find(|overlay| overlay.id == id && overlay.plugin == plugin)
            .ok_or_else(overlay_not_found)
    }
}

fn overlay_not_found() -> RpcError {
    RpcError::new(OVERLAY_NOT_FOUND, "unknown overlay")
}

fn sanitize_lines(lines: Vec<OverlayLine>) -> Vec<OverlayLine> {
    lines
        .into_iter()
        .map(|line| OverlayLine {
            spans: line
                .spans
                .into_iter()
                .map(|span| kawi_plugin::OverlaySpan {
                    text: sanitize(&span.text),
                    style: span.style,
                })
                .collect(),
        })
        .collect()
}
