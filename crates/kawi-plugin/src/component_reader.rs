use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub(crate) const MAX_COMPONENT_BYTES: u64 = 64 * 1024 * 1024;
const OVERSIZED_MESSAGE: &str = "component exceeds the maximum size";

#[derive(Debug)]
pub(crate) enum ComponentReadError {
    Io(io::Error),
    TooLarge,
}

impl fmt::Display for ComponentReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::TooLarge => formatter.write_str(OVERSIZED_MESSAGE),
        }
    }
}

impl std::error::Error for ComponentReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::TooLarge => None,
        }
    }
}

pub(crate) fn read_guidance(error: &ComponentReadError) -> &'static str {
    match error {
        ComponentReadError::Io(_) => "check the component path in plugin.toml",
        ComponentReadError::TooLarge => "reduce the component size",
    }
}

pub(crate) fn read_component(path: &Path, max_bytes: u64) -> Result<Vec<u8>, ComponentReadError> {
    let file = File::open(path).map_err(ComponentReadError::Io)?;
    let metadata = file.metadata().map_err(ComponentReadError::Io)?;
    if metadata.len() > max_bytes {
        return Err(ComponentReadError::TooLarge);
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(ComponentReadError::Io)?;
    if bytes.len() as u64 > max_bytes {
        return Err(ComponentReadError::TooLarge);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn temp_file(name: &str, len: usize) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "kawi-component-reader-{}-{name}.wasm",
            std::process::id()
        ));
        fs::write(&path, vec![0; len]).unwrap();
        path
    }

    #[test]
    fn accepts_a_component_at_the_size_limit() {
        let path = temp_file("at-limit", 16);
        assert_eq!(read_component(&path, 16).unwrap().len(), 16);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_a_component_over_the_size_limit() {
        let path = temp_file("over-limit", 17);
        assert!(matches!(
            read_component(&path, 16),
            Err(ComponentReadError::TooLarge)
        ));
        fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_content_over_the_limit_when_metadata_is_smaller() {
        assert!(matches!(
            read_component(Path::new("/dev/zero"), 16),
            Err(ComponentReadError::TooLarge)
        ));
    }
}
