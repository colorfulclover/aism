use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use aism_core::{Collected, Warning};

use crate::manifest::{
    ImportEntry, ImportLog, Manifest, ManifestFile, Reason, SCHEMA_VERSION, parse_versioned,
};
use crate::util::{compact, create_private, create_private_dir, mode_of, now, sha256_file};
use crate::{Error, Result, Root};

const COPY_ATTEMPTS: usize = 3;

/// The id of a backup, also the name of its directory.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BackupId(pub String);

impl std::fmt::Display for BackupId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a backup is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupMeta {
    pub reason: Reason,
    pub source: String,
    pub session_id: String,
    pub root_kind: String,
}

/// A line of `backup list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSummary {
    pub id: BackupId,
    pub created_at: String,
    pub reason: Reason,
    pub source: String,
    pub session_id: String,
    pub files: usize,
    pub size: u64,
}

/// The result of checking a backup's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    pub checked: usize,
    pub problems: Vec<String>,
}

impl VerifyReport {
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Backups and import records, kept under one data directory.
#[derive(Debug, Clone)]
pub struct BackupStore {
    dir: PathBuf,
}

impl BackupStore {
    /// `dir` is aism's data directory (see [`crate::data_dir`]).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        BackupStore { dir: dir.into() }
    }

    pub(crate) fn backups_dir(&self) -> PathBuf {
        self.dir.join("backups")
    }

    /// Copies files byte for byte into a new backup.
    ///
    /// A file that changes while it is copied is copied again, up to three
    /// times. The backup becomes visible only when it is complete.
    pub fn create(&self, root: &Root, files: &[PathBuf], meta: BackupMeta) -> Result<BackupId> {
        // Check every path before creating anything.
        let mut sources = Vec::with_capacity(files.len());
        for rel in files {
            let full = root.join(rel)?;
            if !full.is_file() {
                return Err(Error::NotFound(rel.clone()));
            }
            sources.push(full);
        }
        let created = now();
        let (id, partial) = self.new_dir(created, &meta.session_id)?;
        let result = self.fill(&partial, files, &sources, &meta, created, &id);
        match result {
            Ok(()) => {
                let done = self.backups_dir().join(&id.0);
                if let Err(e) = fs::rename(&partial, &done) {
                    let _ = fs::remove_dir_all(&partial);
                    return Err(e.into());
                }
                Ok(id)
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&partial);
                Err(e)
            }
        }
    }

    fn new_dir(
        &self,
        created: aism_core::Timestamp,
        session_id: &str,
    ) -> Result<(BackupId, PathBuf)> {
        let base = self.backups_dir();
        if !base.exists() {
            if let Some(parent) = base.parent() {
                fs::create_dir_all(parent)?;
            }
            create_private_dir(&base)?;
        }
        let short: String = session_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        let short = if short.is_empty() {
            "session".to_string()
        } else {
            short
        };
        let stem = format!("{}-{short}", compact(created));
        for n in 1..1000 {
            let name = if n == 1 {
                stem.clone()
            } else {
                format!("{stem}-{n}")
            };
            if base.join(&name).exists() {
                continue;
            }
            let partial = base.join(format!("{name}.partial"));
            match create_private_dir(&partial) {
                Ok(()) => return Ok((BackupId(name), partial)),
                Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(Error::Corrupt("could not choose a backup id".into()))
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(
        &self,
        partial: &Path,
        rels: &[PathBuf],
        sources: &[PathBuf],
        meta: &BackupMeta,
        created: aism_core::Timestamp,
        id: &BackupId,
    ) -> Result<()> {
        let files_dir = partial.join("files");
        create_private_dir(&files_dir)?;
        let mut entries = Vec::new();
        for (i, (rel, src)) in rels.iter().zip(sources).enumerate() {
            let dest = files_dir.join(i.to_string());
            let (size, sha256, mode) = copy_stable(src, &dest, rel)?;
            entries.push(ManifestFile {
                relative_path: rel_string(rel),
                size,
                sha256,
                mode,
            });
        }
        let manifest = Manifest {
            schema_version: SCHEMA_VERSION,
            backup_id: id.0.clone(),
            created_at: created.to_rfc3339(),
            aism_version: env!("CARGO_PKG_VERSION").to_string(),
            reason: meta.reason,
            source: meta.source.clone(),
            session_id: meta.session_id.clone(),
            root_kind: meta.root_kind.clone(),
            files: entries,
        };
        let json =
            serde_json::to_vec_pretty(&manifest).map_err(|e| Error::Corrupt(e.to_string()))?;
        create_private(&partial.join("manifest.json"), &json)
    }

    /// Reads a backup's manifest. The id must be exact; see [`BackupStore::resolve`].
    pub fn manifest(&self, id: &BackupId) -> Result<Manifest> {
        let path = self.backups_dir().join(&id.0).join("manifest.json");
        let text = fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::NoSuchBackup(id.0.clone())
            } else {
                e.into()
            }
        })?;
        parse_versioned(&text)
    }

    /// Turns a full id or a unique prefix into a backup id.
    pub fn resolve(&self, prefix: &str) -> Result<BackupId> {
        let names = self.names()?;
        if names.iter().any(|n| n == prefix) {
            return Ok(BackupId(prefix.to_string()));
        }
        let hits: Vec<String> = names
            .into_iter()
            .filter(|n| !prefix.is_empty() && n.starts_with(prefix))
            .collect();
        match hits.len() {
            0 => Err(Error::NoSuchBackup(prefix.to_string())),
            1 => Ok(BackupId(hits.into_iter().next().unwrap_or_default())),
            _ => Err(Error::Ambiguous(hits.into_iter().take(5).collect())),
        }
    }

    fn names(&self) -> Result<Vec<String>> {
        let base = self.backups_dir();
        let mut names = Vec::new();
        match fs::read_dir(&base) {
            Ok(rd) => {
                for entry in rd {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if entry.file_type()?.is_dir() && !name.ends_with(".partial") {
                        names.push(name);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        names.sort();
        Ok(names)
    }

    /// Lists complete backups, newest first. Damaged ones are skipped with a warning.
    pub fn list(&self) -> Result<Collected<Vec<BackupSummary>>> {
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        for name in self.names()? {
            let id = BackupId(name.clone());
            match self.manifest(&id) {
                Ok(m) => out.push(BackupSummary {
                    id,
                    created_at: m.created_at,
                    reason: m.reason,
                    source: m.source,
                    session_id: m.session_id,
                    files: m.files.len(),
                    size: m.files.iter().map(|f| f.size).sum(),
                }),
                Err(e) => warnings.push(Warning::new(format!("skipped backup: {e}")).at(name)),
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
        Ok(Collected::new(out).with_warnings(warnings))
    }

    /// Checks every copied file against the manifest (size and SHA-256).
    pub fn verify(&self, id: &BackupId) -> Result<VerifyReport> {
        let manifest = self.manifest(id)?;
        let dir = self.backups_dir().join(&id.0).join("files");
        let mut problems = Vec::new();
        for (i, f) in manifest.files.iter().enumerate() {
            match sha256_file(&dir.join(i.to_string())) {
                Ok((sha, size)) => {
                    if size != f.size {
                        problems.push(format!("{}: size differs", f.relative_path));
                    } else if sha != f.sha256 {
                        problems.push(format!("{}: hash differs", f.relative_path));
                    }
                }
                Err(_) => problems.push(format!("{}: copy is missing", f.relative_path)),
            }
        }
        Ok(VerifyReport {
            checked: manifest.files.len(),
            problems,
        })
    }

    pub(crate) fn read_copy(&self, id: &BackupId, index: usize) -> Result<Vec<u8>> {
        Ok(fs::read(
            self.backups_dir()
                .join(&id.0)
                .join("files")
                .join(index.to_string()),
        )?)
    }

    /// Appends a record to `imports.json` (atomically).
    pub fn record_import(&self, entry: ImportEntry) -> Result<()> {
        let path = self.dir.join("imports.json");
        let mut log = self.read_log(&path)?;
        log.imports.push(entry);
        let json = serde_json::to_vec_pretty(&log).map_err(|e| Error::Corrupt(e.to_string()))?;
        fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(crate::util::temp_name());
        create_private(&tmp, &json)?;
        if let Err(e) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    pub fn imports(&self) -> Result<Vec<ImportEntry>> {
        Ok(self.read_log(&self.dir.join("imports.json"))?.imports)
    }

    fn read_log(&self, path: &Path) -> Result<ImportLog> {
        match fs::read_to_string(path) {
            Ok(text) => parse_versioned(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ImportLog {
                schema_version: SCHEMA_VERSION,
                imports: Vec::new(),
            }),
            Err(e) => Err(e.into()),
        }
    }
}

fn rel_string(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Copies `src` to `dest`, hashing as it goes, and retries if `src` changed meanwhile.
fn copy_stable(src: &Path, dest: &Path, rel: &Path) -> Result<(u64, String, Option<u32>)> {
    for _ in 0..COPY_ATTEMPTS {
        let before = fs::metadata(src)?;
        let (size, sha256) = copy_hashing(src, dest)?;
        let after = fs::metadata(src)?;
        let stable = before.len() == after.len()
            && before.modified().ok() == after.modified().ok()
            && size == after.len();
        if stable {
            return Ok((size, sha256, mode_of(&before)));
        }
        fs::remove_file(dest)?;
    }
    Err(Error::Unstable(rel.to_path_buf()))
}

fn copy_hashing(src: &Path, dest: &Path) -> Result<(u64, String)> {
    use sha2::{Digest, Sha256};
    let mut input = File::open(src)?;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut output = opts.open(dest)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        total += n as u64;
    }
    output.sync_all()?;
    let sha: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((total, sha))
}
