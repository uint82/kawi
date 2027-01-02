use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::fixture;
use super::shim;
use crate::corpus::IsolatedApp;
use crate::measure;
use crate::session::Session;

const PLUGIN_NAME: &str = fixture::PLUGIN_NAME;
const DEFAULT_TIMEOUT_MS: u64 = 1000;

pub enum Rustfmt {
    Real,
    Missing,
    Shim { capture: bool },
}

pub struct Settings {
    pub after_save: bool,
    pub timeout_ms: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            after_save: false,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        }
    }
}

pub struct Running {
    pub session: Session,
    _fifo: Option<fs::File>,
    pub app: IsolatedApp,
    pub sample: PathBuf,
    shim_script: Option<PathBuf>,
}

impl Running {
    pub fn start(tag: &str, text: &str, settings: Settings, rustfmt: Rustfmt) -> Result<Self> {
        let app = IsolatedApp::new(&format!("formatter-{tag}"))?;
        let workspace = fixture::fresh_workspace(&app);
        let sample = fixture::prepare(&workspace, text)?;
        fixture::add_other_file(&workspace)?;
        fixture::write_settings(&app, settings.after_save, settings.timeout_ms)?;
        app.install_example(PLUGIN_NAME)?;
        let is_shim = matches!(&rustfmt, Rustfmt::Shim { .. });
        let capture = matches!(&rustfmt, Rustfmt::Shim { capture: true });
        let mut fifo = None;
        let path_override = match rustfmt {
            Rustfmt::Real => Some(PathBuf::from("/usr/bin:/bin")),
            Rustfmt::Missing => {
                let empty = app.root().join("empty-path");
                fs::create_dir_all(&empty)?;
                Some(empty)
            }
            Rustfmt::Shim { .. } => {
                let dir = shim::install(&app, &workspace, capture)?;
                fifo = Some(shim::open_fifo(&workspace)?);
                Some(dir)
            }
        };
        let shim_script = path_override
            .as_deref()
            .filter(|_| is_shim)
            .map(shim::script_path);
        let command = fixture::command(&app, &sample, None, path_override.as_deref());
        let mut session = Session::spawn(command)?;
        measure::await_startup(&mut session)?;
        measure::poll_plugin_ready(&mut session, PLUGIN_NAME)?;
        if let Some(script) = &shim_script {
            shim::ensure_clear(script)?;
        }
        Ok(Self {
            session,
            _fifo: fifo,
            app,
            sample,
            shim_script,
        })
    }

    pub fn shim_script(&self) -> Option<&Path> {
        self.shim_script.as_deref()
    }

    pub fn disk(&self) -> Result<String> {
        fs::read_to_string(&self.sample)
            .with_context(|| format!("failed to read {}", self.sample.display()))
    }

    pub fn wait_until<F>(
        &mut self,
        since: Instant,
        what: &str,
        mut predicate: F,
    ) -> Result<crate::screen::Frame>
    where
        F: FnMut(&crate::screen::Frame) -> bool,
    {
        self.session
            .wait_until(Duration::from_secs(5), what, |frame| {
                frame.at >= since && predicate(frame)
            })
    }

    pub fn wait_disk(&mut self, expected: &str, what: &str) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if self.disk()? == expected {
                return Ok(());
            }
            if Instant::now() >= deadline {
                anyhow::bail!("timed out waiting for {what}; disk has different contents");
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn observe_no_timeout(&mut self, until: Instant) -> Result<()> {
        shim::observe_no_timeout(&mut self.session, until)
    }

    pub fn quit(mut self) -> Result<()> {
        measure::quit(&mut self.session)?;
        if let Some(script) = &self.shim_script {
            shim::ensure_clear(script)?;
        }
        Ok(())
    }
}
