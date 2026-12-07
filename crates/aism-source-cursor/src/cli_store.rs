//! The CLI store: `<root>/chats/<hash>/<id>/store.db`.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};

use aism_core::{
    Collected, Error, Result, Session, SessionSummary, Timestamp, Warning, WarningCode,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::backend::{Backend, unreadable, value_bytes};
use crate::cli_assemble::assemble;
use crate::protobuf::{field1_refs, unhex};
use crate::snapshot::Snapshots;
use crate::summary::{Facts, summarize};
use crate::text::{from_epoch, is_safe_id};
use crate::warn::Capped;

pub(crate) struct CliBackend {
    root: PathBuf,
}

impl CliBackend {
    pub(crate) fn new(root: PathBuf) -> Self {
        CliBackend { root }
    }

    /// `(id, store.db)` for every conversation directory, in a stable order.
    fn stores(&self) -> Result<Vec<(String, PathBuf)>> {
        let chats = self.root.join("chats");
        let mut found = Vec::new();
        let hashes = match fs::read_dir(&chats) {
            Ok(h) => h,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(found),
            Err(e) => return Err(e.into()),
        };
        for hash in hashes.filter_map(|e| e.ok()) {
            let Ok(ids) = fs::read_dir(hash.path()) else {
                continue;
            };
            for entry in ids.filter_map(|e| e.ok()) {
                let Some(id) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                let db = entry.path().join("store.db");
                if is_safe_id(&id) && db.is_file() {
                    found.push((id, db));
                }
            }
        }
        found.sort();
        Ok(found)
    }
}

impl Backend for CliBackend {
    fn present(&self) -> bool {
        self.root.join("chats").is_dir()
    }

    fn list(&self, snaps: &Snapshots) -> Result<Collected<Vec<SessionSummary>>> {
        let mut warnings = Vec::new();
        let mut summaries = Vec::new();
        for (id, db) in self.stores()? {
            match read_store(snaps, &id, &db, &mut warnings) {
                Ok(Some(session)) if !session.messages.is_empty() => {
                    summaries.push(session.summary)
                }
                Ok(_) => {}
                Err(reason) => warnings.push(unreadable(&id, &reason)),
            }
        }
        summaries.sort_by(|a, b| {
            (Reverse(a.updated_at), &a.id.0).cmp(&(Reverse(b.updated_at), &b.id.0))
        });
        Ok(Collected::new(summaries).with_warnings(warnings))
    }

    fn load(&self, snaps: &Snapshots, id: &str) -> Result<Option<Collected<Session>>> {
        if !is_safe_id(id) {
            return Ok(None);
        }
        let Some((_, db)) = self.stores()?.into_iter().find(|(i, _)| i == id) else {
            return Ok(None);
        };
        let mut warnings = Vec::new();
        match read_store(snaps, id, &db, &mut warnings) {
            Ok(Some(session)) => Ok(Some(Collected::new(session).with_warnings(warnings))),
            Ok(None) => Ok(None),
            Err(reason) => Err(Error::Parse(reason)),
        }
    }
}

/// Reads one store. `Ok(None)` means the file holds no conversation (no
/// `blobs` table); `Err` carries the reason it could not be read.
fn read_store(
    snaps: &Snapshots,
    id: &str,
    db: &Path,
    warnings: &mut Vec<Warning>,
) -> std::result::Result<Option<Session>, String> {
    let label = format!("{id}/store.db");
    let conn = snaps.open(db, "cli", warnings).map_err(|e| e.to_string())?;
    let has_blobs: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'blobs'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if has_blobs.is_none() {
        return Ok(None);
    }
    let meta = read_meta(&conn)?;
    let root_id = meta
        .get("latestRootBlobId")
        .and_then(Value::as_str)
        .ok_or("the metadata has no root blob")?;
    let root = blob(&conn, root_id)?.ok_or("the root blob is missing")?;
    let refs = field1_refs(&root).ok_or("the root blob is not valid protobuf")?;

    let mut values = Vec::new();
    let mut capped = Capped::new(label.clone());
    for r in refs {
        match blob(&conn, &r)? {
            None => capped.push(
                warnings,
                Warning::coded(
                    WarningCode::UnreadableMessage,
                    vec![r.clone()],
                    format!("a referenced message blob is missing: {r}"),
                )
                .at(label.clone()),
            ),
            Some(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(v) => values.push(v),
                Err(e) => capped.push(
                    warnings,
                    Warning::coded(
                        WarningCode::InvalidJsonLine,
                        vec![e.to_string()],
                        format!("a message blob is not valid JSON: {e}"),
                    )
                    .at(label.clone()),
                ),
            },
        }
    }
    capped.finish(warnings);

    let model = meta
        .get("lastUsedModel")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty());
    let messages = assemble(&values, model, &label, warnings);

    let sidecar = read_sidecar(db, &label, warnings);
    let meta_name = meta
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .map(str::to_string);
    let facts = Facts {
        title: meta_name.or(sidecar.title),
        started_at: meta
            .get("createdAt")
            .and_then(Value::as_i64)
            .map(from_epoch),
        updated_at: sidecar.updated_at,
        cwd: sidecar.cwd,
        mtime: fs::metadata(db).and_then(|m| m.modified()).ok(),
    };
    let summary = summarize(id.to_string(), &messages, facts);
    Ok(Some(Session::new(summary, messages)))
}

fn read_meta(conn: &Connection) -> std::result::Result<Value, String> {
    let hex: String = conn
        .query_row("SELECT value FROM meta LIMIT 1", [], |r| r.get(0))
        .map_err(|e| format!("no metadata: {e}"))?;
    let bytes = unhex(hex.trim()).ok_or("the metadata is not hex")?;
    serde_json::from_slice(&bytes).map_err(|e| format!("the metadata is not JSON: {e}"))
}

fn blob(conn: &Connection, id: &str) -> std::result::Result<Option<Vec<u8>>, String> {
    let v: Option<rusqlite::types::Value> = conn
        .query_row("SELECT data FROM blobs WHERE id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(v.and_then(value_bytes))
}

#[derive(Default)]
struct Sidecar {
    title: Option<String>,
    cwd: Option<String>,
    updated_at: Option<Timestamp>,
}

/// `meta.json` next to `store.db`. It is optional; a broken one is a warning.
fn read_sidecar(db: &Path, label: &str, warnings: &mut Vec<Warning>) -> Sidecar {
    let Some(path) = db.parent().map(|p| p.join("meta.json")) else {
        return Sidecar::default();
    };
    let Ok(bytes) = fs::read(&path) else {
        return Sidecar::default();
    };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
        warnings.push(
            Warning::coded(
                WarningCode::InvalidJsonLine,
                vec!["meta.json".to_string()],
                "meta.json is not valid JSON",
            )
            .at(label.to_string()),
        );
        return Sidecar::default();
    };
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    Sidecar {
        title: text("title"),
        cwd: text("cwd"),
        updated_at: v.get("updatedAtMs").and_then(Value::as_i64).map(from_epoch),
    }
}
