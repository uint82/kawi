use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, ensure, Context, Result};
use portable_pty::CommandBuilder;
use sha2::{Digest, Sha256};

use kawi_plugin::{validate_component_path, LockedPlugin, PluginLock};

pub const CORPUS_ROOT: &str = "/tmp/kawi-fuzzy-100k";
pub const FILE_COUNT: usize = 100_000;
pub const SAMPLE_FIRST_LINE: &str = "first sample line";

const MARKER_PATH: &str = "/tmp/kawi-fuzzy-100k.ready";
const MARKER_VERSION: &str = "kawi-fuzzy-100k-v1";
const SAMPLE_RELATIVE: &str = "group-000/nested-0/bucket-00/file-00-apple.txt";
const SAMPLE_CONTENT: &str = "first sample line\nsecond sample line\n";
const GROUP_COUNT: usize = 100;
const BUCKET_COUNT: usize = 20;
const FILES_PER_BUCKET: usize = 50;
const WORDS: [&str; 7] = [
    "apple", "birch", "cedar", "delta", "ember", "frost", "grove",
];
const LOCK_SOURCE: &str = "gate/local";
const LOCK_COMMIT: &str = "1111111111111111111111111111111111111111";
const LOCK_API_FALLBACK: i64 = 1;
const TERM: &str = "xterm-256color";

pub struct Corpus {
    pub root: PathBuf,
    pub sample: PathBuf,
}

pub fn prepare() -> Result<Corpus> {
    let root = PathBuf::from(CORPUS_ROOT);
    let sample = root.join(SAMPLE_RELATIVE);
    let marker = format!("{MARKER_VERSION} files={FILE_COUNT}\n");
    let marker_matches = fs::read_to_string(MARKER_PATH)
        .map(|text| text == marker)
        .unwrap_or(false);
    if marker_matches && sample.is_file() {
        return Ok(Corpus { root, sample });
    }
    if root.exists() {
        fs::remove_dir_all(&root)
            .with_context(|| format!("failed to clear corpus at {}", root.display()))?;
    }
    fs::create_dir_all(&root)
        .with_context(|| format!("failed to create corpus at {}", root.display()))?;
    build_files(&root)?;
    ensure!(sample.is_file(), "corpus sample is missing");
    fs::write(MARKER_PATH, marker).context("failed to write corpus marker")?;
    Ok(Corpus { root, sample })
}

pub fn warm_cache(corpus: &Corpus) -> Result<usize> {
    warm_directory(&corpus.root)
}

fn build_files(root: &Path) -> Result<()> {
    for group in 0..GROUP_COUNT {
        let group_dir = root
            .join(format!("group-{group:03}"))
            .join(format!("nested-{}", group % 7));
        for bucket in 0..BUCKET_COUNT {
            let directory = group_dir.join(format!("bucket-{bucket:02}"));
            fs::create_dir_all(&directory)
                .with_context(|| format!("failed to create {}", directory.display()))?;
            for file in 0..FILES_PER_BUCKET {
                let word = WORDS[(group + bucket + file) % WORDS.len()];
                let path = directory.join(format!("file-{file:02}-{word}.txt"));
                if group == 0 && bucket == 0 && file == 0 {
                    fs::write(&path, SAMPLE_CONTENT)
                        .with_context(|| format!("failed to write {}", path.display()))?;
                } else {
                    File::create(&path)
                        .with_context(|| format!("failed to create {}", path.display()))?;
                }
            }
        }
    }
    Ok(())
}

fn warm_directory(directory: &Path) -> Result<usize> {
    let mut files = 0;
    for entry in fs::read_dir(directory)
        .with_context(|| format!("failed to read {}", directory.display()))?
    {
        let entry = entry?;
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            files += warm_directory(&entry.path())?;
        } else if metadata.is_file() {
            files += 1;
        }
    }
    Ok(files)
}

pub struct IsolatedApp {
    root: PathBuf,
}

impl IsolatedApp {
    pub fn new(tag: &str) -> Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let root =
            std::env::temp_dir().join(format!("kawi-fuzzy-gate-{tag}-{}-{nanos}", process::id()));
        for directory in ["home", "config", "data", "state", "cache"] {
            fs::create_dir_all(root.join(directory))
                .with_context(|| format!("failed to create {}", root.join(directory).display()))?;
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn install_fuzzy_finder(&self) -> Result<()> {
        self.install_example("fuzzy-finder")
    }

    pub fn install_example(&self, expected_name: &str) -> Result<()> {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/plugins")
            .join(expected_name);
        self.install_source(expected_name, &source)
    }

    pub fn install_source(&self, expected_name: &str, source: &Path) -> Result<()> {
        let manifest_text = fs::read_to_string(source.join("plugin.toml"))
            .with_context(|| format!("failed to read {expected_name} plugin.toml"))?;
        let manifest: toml::Value = toml::from_str(&manifest_text)
            .with_context(|| format!("failed to parse {expected_name} plugin.toml"))?;
        let component = manifest
            .get("component")
            .and_then(toml::Value::as_str)
            .context("plugin manifest has no component")?;
        let bytes = fs::read(source.join(component))
            .with_context(|| format!("failed to read {expected_name} component {component}"))?;
        self.install_component(expected_name, &manifest_text, component, &bytes)
    }

    pub fn install_component(
        &self,
        expected_name: &str,
        manifest_text: &str,
        component: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let manifest: toml::Value =
            toml::from_str(manifest_text).context("failed to parse plugin manifest")?;
        let name = manifest
            .get("name")
            .and_then(toml::Value::as_str)
            .context("plugin manifest has no name")?;
        ensure!(
            name == expected_name,
            "unexpected plugin name {name}, expected {expected_name}"
        );
        let declared_component = manifest
            .get("component")
            .and_then(toml::Value::as_str)
            .context("plugin manifest has no component")?;
        ensure!(
            declared_component == component,
            "plugin component {declared_component} does not match {component}"
        );
        validate_component_path(component).map_err(anyhow::Error::msg)?;
        let digest = format!("sha256:{:x}", Sha256::digest(bytes));
        let declared = manifest
            .get("sha256")
            .and_then(toml::Value::as_str)
            .context("plugin manifest has no sha256")?;
        ensure!(
            declared == digest,
            "plugin artifact hash {digest} does not match manifest {declared}"
        );
        let protocol = manifest
            .get("protocol")
            .and_then(toml::Value::as_integer)
            .unwrap_or(LOCK_API_FALLBACK);
        let api = u64::try_from(protocol).context("plugin protocol is negative")?;

        let installed = self.root.join("data/kawi/plugins").join(name);
        fs::create_dir_all(&installed)
            .with_context(|| format!("failed to create {}", installed.display()))?;
        fs::write(installed.join("plugin.toml"), manifest_text)
            .context("failed to install plugin manifest")?;
        fs::write(installed.join(component), bytes)
            .context("failed to install plugin component")?;

        let mut lock = PluginLock::default();
        lock.plugins.insert(
            name.to_string(),
            LockedPlugin {
                source: LOCK_SOURCE.to_string(),
                reference: None,
                commit: LOCK_COMMIT.to_string(),
                signer: None,
                sha256: digest,
                api,
                enabled: true,
            },
        );
        let lock_path = self.root.join("config/kawi/plugins.lock");
        lock.save(&lock_path).map_err(anyhow::Error::msg)?;
        Ok(())
    }

    pub fn command(&self, sample: &Path) -> CommandBuilder {
        self.command_in(sample, Path::new(CORPUS_ROOT))
    }

    pub fn command_in(&self, sample: &Path, cwd: &Path) -> CommandBuilder {
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_kawi"));
        command.arg(sample);
        command.cwd(cwd);
        command.env("TERM", TERM);
        command.env("HOME", self.root.join("home"));
        command.env("XDG_CONFIG_HOME", self.root.join("config"));
        command.env("XDG_DATA_HOME", self.root.join("data"));
        command.env("XDG_STATE_HOME", self.root.join("state"));
        command.env("XDG_CACHE_HOME", self.root.join("cache"));
        command
    }

    pub fn memory_report_path(&self) -> PathBuf {
        self.root.join("plugin-memory.json")
    }

    pub fn reported_command(&self, sample: &Path, report: &Path) -> CommandBuilder {
        let mut command = self.command(sample);
        command.env("KAWI_PLUGIN_MEMORY_REPORT", report);
        command
    }
}

impl Drop for IsolatedApp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn require_success(status: portable_pty::ExitStatus) -> Result<()> {
    if status.success() {
        Ok(())
    } else {
        bail!("kawi exited with {status:?}")
    }
}
