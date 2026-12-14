use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result};
use notify::event::{AccessKind, AccessMode, EventKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

mod clock;
mod debounce;
mod fingerprint;

#[cfg(test)]
mod tests;

pub use fingerprint::Fingerprint;

use clock::WatchOptions;
use debounce::Debounce;

const DEBOUNCE: Duration = Duration::from_millis(75);
const TICK: Duration = Duration::from_millis(10);
#[cfg(test)]
const WATCH_READY_TIMEOUT: Duration = Duration::from_secs(5);

pub struct WatchService {
    commands: Sender<Command>,
    events: Receiver<Vec<PathBuf>>,
    worker: Option<JoinHandle<()>>,
}

enum Command {
    Watch {
        directories: BTreeSet<PathBuf>,
        ready: Option<Sender<()>>,
    },
    Shutdown,
}

impl WatchService {
    pub fn new(wake: Sender<()>) -> Result<Self> {
        Self::with_options(wake, WatchOptions::new(DEBOUNCE, TICK))
    }

    fn with_options(wake: Sender<()>, options: WatchOptions) -> Result<Self> {
        let (raw_events, raw_receiver) = mpsc::channel();
        let (commands, command_receiver) = mpsc::channel();
        let (events, event_receiver) = mpsc::channel();
        let watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let Ok(event) = event else {
                return;
            };
            if !interesting(&event.kind) {
                return;
            }
            let _ = raw_events.send(event.paths);
        })
        .context("create file watcher")?;
        let worker = thread::Builder::new()
            .name("kawi-watch".to_string())
            .spawn(move || {
                run_worker(
                    watcher,
                    raw_receiver,
                    command_receiver,
                    events,
                    wake,
                    options,
                );
            })
            .context("spawn file watcher")?;
        Ok(Self {
            commands,
            events: event_receiver,
            worker: Some(worker),
        })
    }

    pub fn watch_directories<'a>(&self, directories: impl IntoIterator<Item = &'a Path>) {
        let directories = directories.into_iter().map(Path::to_path_buf).collect();
        self.send_watch(directories, None);
    }

    fn send_watch(&self, directories: BTreeSet<PathBuf>, ready: Option<Sender<()>>) {
        let _ = self.commands.send(Command::Watch { directories, ready });
    }

    #[cfg(test)]
    pub(crate) fn watch_directories_and_wait<'a>(
        &self,
        directories: impl IntoIterator<Item = &'a Path>,
    ) {
        let directories = directories.into_iter().map(Path::to_path_buf).collect();
        let (ready, installed) = mpsc::channel();
        self.send_watch(directories, Some(ready));
        let _ = installed.recv_timeout(WATCH_READY_TIMEOUT);
    }

    pub fn try_recv_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        while let Ok(batch) = self.events.try_recv() {
            paths.extend(batch);
        }
        paths.sort();
        paths.dedup();
        paths
    }

    pub fn detach(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        self.worker.take();
    }
}

impl Drop for WatchService {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run_worker(
    mut watcher: RecommendedWatcher,
    events: Receiver<Vec<PathBuf>>,
    commands: Receiver<Command>,
    output: Sender<Vec<PathBuf>>,
    wake: Sender<()>,
    options: WatchOptions,
) {
    let mut watched = BTreeSet::new();
    let mut debounce = Debounce::new(options.debounce);
    loop {
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Watch { directories, ready } => {
                    sync_watches(&mut watcher, &mut watched, &directories);
                    if let Some(ready) = ready {
                        let _ = ready.send(());
                    }
                }
                Command::Shutdown => return,
            }
        }
        let now = options.clock.now();
        let timeout = debounce.wait_timeout(now, options.tick);
        match events.recv_timeout(timeout) {
            Ok(paths) => debounce.push(changed_paths(paths, &watched), options.clock.now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(batch) = debounce.take_ready(options.clock.now()) else {
            continue;
        };
        if output.send(batch).is_ok() {
            let _ = wake.send(());
        }
    }
}

fn sync_watches(
    watcher: &mut RecommendedWatcher,
    watched: &mut BTreeSet<PathBuf>,
    parents: &BTreeSet<PathBuf>,
) {
    for path in watched.difference(parents) {
        let _ = watcher.unwatch(path);
    }
    watched.retain(|path| parents.contains(path));
    // Rewatch every path on purpose: notify drops the kernel watch when a
    // watched directory is deleted, so an entry in `watched` can be stale.
    // Watching an already-watched path is idempotent, and this re-arms it
    // once the directory comes back.
    for path in parents {
        if path.is_dir() && watcher.watch(path, RecursiveMode::NonRecursive).is_ok() {
            watched.insert(path.clone());
        }
    }
}

fn interesting(kind: &EventKind) -> bool {
    match kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true,
        EventKind::Access(_) => false,
        _ => true,
    }
}

// An inotify queue overflow arrives as a path-less event: notify knows events
// were lost but not which ones. Rescanning the watched directories is the only
// way to recover, and it is rare enough that a read_dir per watch is fine.
fn changed_paths(paths: Vec<PathBuf>, watched: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    if !paths.is_empty() {
        return paths;
    }
    let mut paths = Vec::new();
    for directory in watched {
        paths.push(directory.clone());
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        paths.extend(entries.filter_map(|entry| entry.ok().map(|entry| entry.path())));
    }
    paths
}
