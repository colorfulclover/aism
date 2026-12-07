use std::path::PathBuf;

use crate::backup::{BackupId, BackupMeta, BackupStore};
use crate::manifest::Reason;
use crate::util::{sha256_file, sha256_hex};
use crate::writer::{Existing, Item, apply};
use crate::{Error, Result, Root};

/// How to restore.
#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreOptions {
    /// Replace files whose content differs from the backup (the current state is backed up first).
    pub force: bool,
    /// Report what would happen without writing.
    pub dry_run: bool,
}

/// What a restore did (or, for a dry run, would do). Paths are relative to the root.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RestoreReport {
    /// Files created or replaced.
    pub restored: Vec<PathBuf>,
    /// Files that already had the backed-up content.
    pub unchanged: Vec<PathBuf>,
    /// Files whose content differs (these stop the restore without `force`).
    pub conflicts: Vec<PathBuf>,
    /// The backup of the replaced files, when `force` replaced any.
    pub pre_restore_backup: Option<BackupId>,
}

impl BackupStore {
    /// Puts a backup's files back under `root`.
    ///
    /// All copies are checked against the manifest first; if any is damaged,
    /// nothing is written. Files that already match are left alone. Files that
    /// differ stop the restore unless `force` is set.
    pub fn restore(
        &self,
        id: &BackupId,
        root: &Root,
        opts: RestoreOptions,
    ) -> Result<RestoreReport> {
        let manifest = self.manifest(id)?;
        let verify = self.verify(id)?;
        if !verify.is_ok() {
            return Err(Error::Corrupt(verify.problems.join("; ")));
        }
        let mut report = RestoreReport::default();
        let mut items = Vec::new();
        for (i, f) in manifest.files.iter().enumerate() {
            let rel = PathBuf::from(&f.relative_path);
            let full = root.join(&rel)?;
            if full.exists() {
                if sha256_file(&full)?.0 == f.sha256 {
                    report.unchanged.push(rel);
                    continue;
                }
                report.conflicts.push(rel.clone());
            }
            let bytes = self.read_copy(id, i)?;
            if sha256_hex(&bytes) != f.sha256 {
                return Err(Error::Corrupt(format!("{}: hash differs", f.relative_path)));
            }
            items.push(Item {
                rel,
                bytes,
                mode: f.mode,
            });
        }
        if opts.dry_run {
            report.restored = items.iter().map(|i| i.rel.clone()).collect();
            return Ok(report);
        }
        if !report.conflicts.is_empty() && !opts.force {
            return Err(Error::AlreadyExists(report.conflicts));
        }
        let meta = BackupMeta {
            reason: Reason::PreRestore,
            source: manifest.source.clone(),
            session_id: manifest.session_id.clone(),
            root_kind: manifest.root_kind.clone(),
        };
        let written = apply(root, &items, Existing::Replace, &mut |existing| {
            self.create(root, existing, meta.clone()).map(Some)
        })?;
        report.restored = items.iter().map(|i| i.rel.clone()).collect();
        report.pre_restore_backup = written.backup;
        Ok(report)
    }
}
