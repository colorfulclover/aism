//! The GUI store: `<app>/User/globalStorage/state.vscdb`.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use aism_core::{Collected, Error, Result, Session, SessionSummary, Warning};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::backend::{Backend, unreadable, value_bytes};
use crate::gui_assemble::{Fetched, assemble};
use crate::snapshot::Snapshots;
use crate::summary::{Facts, summarize};
use crate::text::{file_uri_path, from_epoch, is_safe_id};

pub(crate) struct GuiBackend {
    app: PathBuf,
}

impl GuiBackend {
    pub(crate) fn new(app: PathBuf) -> Self {
        GuiBackend { app }
    }

    fn db(&self) -> PathBuf {
        self.app
            .join("User")
            .join("globalStorage")
            .join("state.vscdb")
    }

    fn open(
        &self,
        snaps: &Snapshots,
        warnings: &mut Vec<Warning>,
    ) -> std::result::Result<Connection, String> {
        snaps
            .open(&self.db(), "gui", warnings)
            .map_err(|e| e.to_string())
    }

    /// The cwd of a workspace: the `file://` folder of its `workspace.json`.
    fn cwd(&self, workspace_id: Option<&str>) -> Option<String> {
        let id = workspace_id.filter(|w| is_safe_id(w))?;
        let path = self
            .app
            .join("User")
            .join("workspaceStorage")
            .join(id)
            .join("workspace.json");
        let v: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        file_uri_path(v.get("folder")?.as_str()?)
    }
}

impl Backend for GuiBackend {
    fn present(&self) -> bool {
        self.db().is_file()
    }

    fn list(&self, snaps: &Snapshots) -> Result<Collected<Vec<SessionSummary>>> {
        if !self.present() {
            return Ok(Collected::new(Vec::new()));
        }
        let mut warnings = Vec::new();
        let mut summaries = Vec::new();
        let conn = match self.open(snaps, &mut warnings) {
            Ok(c) => c,
            Err(reason) => {
                warnings.push(unreadable("gui", &reason));
                return Ok(Collected::new(summaries).with_warnings(warnings));
            }
        };
        let rows = match composers(&conn) {
            Ok(r) => r,
            Err(reason) => {
                warnings.push(unreadable("gui", &reason));
                return Ok(Collected::new(summaries).with_warnings(warnings));
            }
        };
        let headers = workspace_ids(&conn);
        for (id, composer) in rows {
            let (session, subagent) = build(self, &conn, &id, &composer, &headers, &mut warnings);
            if !subagent && !session.messages.is_empty() {
                summaries.push(session.summary);
            }
        }
        summaries.sort_by(|a, b| {
            (Reverse(a.updated_at), &a.id.0).cmp(&(Reverse(b.updated_at), &b.id.0))
        });
        Ok(Collected::new(summaries).with_warnings(warnings))
    }

    fn load(&self, snaps: &Snapshots, id: &str) -> Result<Option<Collected<Session>>> {
        if !is_safe_id(id) || !self.present() {
            return Ok(None);
        }
        let mut warnings = Vec::new();
        let conn = self.open(snaps, &mut warnings).map_err(Error::Parse)?;
        let raw: Option<rusqlite::types::Value> = conn
            .query_row(
                "SELECT value FROM cursorDiskKV WHERE key = ?1",
                [format!("composerData:{id}")],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| Error::Parse(e.to_string()))?;
        let Some(composer) = raw
            .and_then(value_bytes)
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            return Ok(None);
        };
        let headers = workspace_ids(&conn);
        let (session, _) = build(self, &conn, id, &composer, &headers, &mut warnings);
        Ok(Some(Collected::new(session).with_warnings(warnings)))
    }
}

/// Every composer row that holds JSON, as `(id, value)`.
fn composers(conn: &Connection) -> std::result::Result<Vec<(String, Value)>, String> {
    let mut stmt = conn
        .prepare("SELECT key, value FROM cursorDiskKV WHERE key LIKE 'composerData:%'")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, rusqlite::types::Value>(1)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        let id = key.trim_start_matches("composerData:").to_string();
        if !is_safe_id(&id) {
            continue;
        }
        if let Some(v) = value_bytes(value).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            out.push((id, v));
        }
    }
    Ok(out)
}

/// `composerId -> workspaceId`. Without the table there are no cwds.
fn workspace_ids(conn: &Connection) -> HashMap<String, String> {
    let Ok(mut stmt) = conn.prepare("SELECT composerId, workspaceId FROM composerHeaders") else {
        return HashMap::new();
    };
    let Ok(rows) = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    }) else {
        return HashMap::new();
    };
    rows.filter_map(|r| r.ok())
        .filter_map(|(id, w)| w.map(|w| (id, w)))
        .collect()
}

/// Builds the session of one composer. The flag tells whether it is a subagent.
fn build(
    gui: &GuiBackend,
    conn: &Connection,
    id: &str,
    composer: &Value,
    headers: &HashMap<String, String>,
    warnings: &mut Vec<Warning>,
) -> (Session, bool) {
    let label = format!("{id}/state.vscdb");
    let order: Vec<String> = composer
        .get("fullConversationHeadersOnly")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|h| h.get("bubbleId").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let items = order
        .into_iter()
        .map(|b| {
            let f = fetch(conn, id, &b);
            (b, f)
        })
        .collect();
    let messages = assemble(items, &label, warnings);

    let text = |k: &str| {
        composer
            .get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let facts = Facts {
        title: text("name"),
        started_at: composer
            .get("createdAt")
            .and_then(Value::as_i64)
            .map(from_epoch),
        updated_at: composer
            .get("lastUpdatedAt")
            .and_then(Value::as_i64)
            .map(from_epoch),
        cwd: gui.cwd(headers.get(id).map(String::as_str)),
        mtime: None,
    };
    let subagent = composer
        .get("subagentInfo")
        .is_some_and(|v| !v.is_null() && v.as_object().is_none_or(|o| !o.is_empty()));
    let summary = summarize(id.to_string(), &messages, facts);
    (Session::new(summary, messages), subagent)
}

fn fetch(conn: &Connection, composer: &str, bubble: &str) -> Fetched {
    let raw: rusqlite::Result<Option<rusqlite::types::Value>> = conn
        .query_row(
            "SELECT value FROM cursorDiskKV WHERE key = ?1",
            [format!("bubbleId:{composer}:{bubble}")],
            |r| r.get(0),
        )
        .optional();
    match raw {
        Ok(Some(v)) => match value_bytes(v).and_then(|b| serde_json::from_slice(&b).ok()) {
            Some(v) => Fetched::Found(v),
            None => Fetched::Broken,
        },
        _ => Fetched::Missing,
    }
}
