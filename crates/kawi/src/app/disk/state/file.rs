use std::path::PathBuf;

use kawi_watch::Fingerprint;

use crate::app::identity::{file_identity, FileIdentity};

use super::{Observation, ObservedFile};

pub(super) struct DiskFile {
    pub(super) path: PathBuf,
    pub(super) identity: Option<FileIdentity>,
    pub(super) base: Option<Fingerprint>,
    pub(super) current: Option<Fingerprint>,
    pub(super) changed: bool,
    pub(super) deleted: bool,
    pub(super) conflict: bool,
    pub(super) dismissed: bool,
}

impl DiskFile {
    pub(super) fn from_source_hash(path: PathBuf, source_hash: Option<[u8; 32]>) -> Self {
        let fingerprint = match source_hash {
            Some(source_hash) => Fingerprint::from_source_hash(&path, &source_hash),
            None => Fingerprint::from_metadata(&path),
        };
        Self::from_fingerprint(path, fingerprint.ok())
    }

    pub(super) fn fingerprint(&self) -> Option<Fingerprint> {
        self.current.or(self.base)
    }

    pub(super) fn from_fingerprint(path: PathBuf, fingerprint: Option<Fingerprint>) -> Self {
        Self::from_observed(
            path.clone(),
            ObservedFile {
                fingerprint,
                identity: file_identity(&path),
            },
        )
    }

    fn from_observed(path: PathBuf, observed: ObservedFile) -> Self {
        Self {
            path,
            identity: observed.identity,
            base: observed.fingerprint,
            current: observed.fingerprint,
            changed: false,
            deleted: false,
            conflict: false,
            dismissed: false,
        }
    }

    pub(super) fn observe(&mut self, observed: ObservedFile) -> Observation {
        if observed.fingerprint.is_some() {
            self.identity = observed.identity;
        }
        let Some(observed) = observed.fingerprint else {
            if self.base.is_none() && self.current.is_none() {
                return Observation::Ignored;
            }
            if self.deleted {
                return Observation::Ignored;
            }
            self.current = None;
            self.changed = true;
            self.deleted = true;
            self.conflict = false;
            self.dismissed = false;
            return Observation::Deleted;
        };
        if self
            .base
            .as_ref()
            .is_some_and(|base| base.matches(&observed))
        {
            self.accept(observed);
            return Observation::Same;
        }
        if !self.deleted
            && self
                .current
                .as_ref()
                .is_some_and(|current| current.matches(&observed))
        {
            return Observation::Ignored;
        }
        self.current = Some(observed);
        self.deleted = false;
        Observation::Changed
    }

    pub(super) fn accept(&mut self, fingerprint: Fingerprint) {
        self.identity = file_identity(&self.path);
        self.base = Some(fingerprint);
        self.current = Some(fingerprint);
        self.changed = false;
        self.deleted = false;
        self.conflict = false;
        self.dismissed = false;
    }

    pub(super) fn accept_current(&mut self) {
        self.base = self.current;
        self.changed = false;
        self.deleted = false;
        self.conflict = false;
        self.dismissed = false;
    }

    pub(super) fn mark_changed(&mut self) {
        self.changed = true;
        self.conflict = false;
        self.dismissed = false;
    }

    pub(super) fn mark_conflict(&mut self) {
        self.changed = true;
        self.conflict = true;
        self.dismissed = false;
    }

    pub(super) fn record_saved(&mut self, fingerprint: Option<Fingerprint>) {
        self.identity = file_identity(&self.path);
        self.base = fingerprint;
        self.current = fingerprint;
        self.changed = false;
        self.deleted = false;
        self.conflict = false;
        self.dismissed = false;
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_support::temp_dir;

    #[test]
    fn missing_source_hash_uses_metadata_only_fingerprint() {
        let dir = temp_dir("disk_file_metadata");
        let path = dir.join("a.txt");
        fs::write(&path, "alpha\n").expect("write");
        let file = DiskFile::from_source_hash(path.clone(), None);
        let expected = Fingerprint::from_metadata(&path).expect("metadata");
        assert_eq!(file.fingerprint(), Some(expected));
        fs::remove_dir_all(dir).expect("cleanup");
    }
}
