//! Antigravity CLI session source for aism.
//!
//! Reads `~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript_full.jsonl`
//! and exposes it as an [`aism_core::SessionSource`]. Files are only ever
//! opened for reading; the SQLite and protobuf data is not touched (ADR-0011).

mod assemble;
mod discovery;
mod metadata;
mod raw;
mod reader;
mod summary;

use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use aism_core::{
    Collected, Error, Result, Session, SessionId, SessionSource, SessionSummary, Warning,
    WarningCode,
};

use metadata::Metadata;

/// Reads Antigravity CLI conversations from its data directory.
#[derive(Debug, Clone)]
pub struct AntigravitySource {
    root: PathBuf,
}

impl AntigravitySource {
    /// Uses `root` as the `antigravity-cli` directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        AntigravitySource { root: root.into() }
    }

    /// The directory this source reads.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<home>/.gemini/antigravity-cli`. The home directory must be known.
    pub fn from_dirs(home: Option<PathBuf>) -> Result<Collected<Self>> {
        let home = home.ok_or_else(|| {
            Error::Io(io::Error::new(
                io::ErrorKind::NotFound,
                "home directory is unknown",
            ))
        })?;
        Ok(Collected::new(Self::new(
            home.join(".gemini").join("antigravity-cli"),
        )))
    }
}

impl SessionSource for AntigravitySource {
    fn name(&self) -> &str {
        "antigravity"
    }

    fn list(&self) -> Result<Collected<Vec<SessionSummary>>> {
        let found = discovery::conversation_ids(&self.root)?;
        let mut warnings = found.warnings;
        let meta = Metadata::read(&self.root, &mut warnings);
        let mut summaries = Vec::new();
        for id in &found.ids {
            match read_session(&self.root, id, &meta) {
                Ok((c, internal)) => {
                    warnings.extend(c.warnings);
                    if !internal && !c.value.messages.is_empty() {
                        summaries.push(c.value.summary);
                    }
                }
                Err(e) => warnings.push(
                    Warning::coded(
                        WarningCode::SessionUnreadable,
                        vec![e.to_string()],
                        format!("could not read the session: {e}"),
                    )
                    .at(id.clone()),
                ),
            }
        }
        summaries.sort_by(|a, b| {
            (Reverse(a.updated_at), &a.id.0).cmp(&(Reverse(b.updated_at), &b.id.0))
        });
        Ok(Collected::new(summaries).with_warnings(warnings))
    }

    fn load(&self, id: &SessionId) -> Result<Collected<Session>> {
        if !discovery::is_safe_id(&id.0) || !discovery::transcript_path(&self.root, &id.0).is_file()
        {
            return Err(Error::NotFound(id.0.clone()));
        }
        let mut warnings = Vec::new();
        let meta = Metadata::read(&self.root, &mut warnings);
        let (mut loaded, _) = read_session(&self.root, &id.0, &meta)?;
        warnings.append(&mut loaded.warnings);
        Ok(loaded.with_warnings(warnings))
    }
}

/// Reads one conversation. List and load share this path. The flag tells
/// whether it is a subagent run.
fn read_session(root: &Path, id: &str, meta: &Metadata) -> Result<(Collected<Session>, bool)> {
    let path = discovery::transcript_path(root, id);
    let label = format!("{id}/transcript_full.jsonl");
    let mut parsed = reader::read_rows(&path, &label)?;
    let asm = assemble::assemble(&parsed.rows, &label, &mut parsed.warnings);
    // The metadata is authoritative; without an entry the first row decides.
    let internal = meta
        .is_internal(id)
        .unwrap_or(!meta.is_known(id) && asm.first_is_system);
    let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
    let summary = summary::summarize(
        SessionId(id.to_string()),
        &asm.messages,
        meta.title(id),
        meta.workspace(id),
        mtime,
    );
    let session = Session::new(summary, asm.messages);
    Ok((
        Collected::new(session).with_warnings(parsed.warnings),
        internal,
    ))
}
