//! Updating the index from a `SessionSource` (ADR-0012).

use std::collections::HashMap;

use aism_core::{Block, Role, Session, SessionSource, SessionSummary, Warning, WarningCode};
use rusqlite::{Connection, params};

use crate::SyncReport;
use crate::error::db;
use aism_core::Result;

type Signature = (Option<i64>, i64);

fn signature(s: &SessionSummary) -> Signature {
    (
        s.updated_at.map(|t| t.unix_millis()),
        s.message_count
            .and_then(|n| i64::try_from(n).ok())
            .unwrap_or(0),
    )
}

pub(crate) fn run(
    conn: &mut Connection,
    name: &str,
    source: &dyn SessionSource,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<SyncReport> {
    // If the listing fails, nothing is changed.
    let listed = source.list()?;
    let mut report = SyncReport::default();
    report.warnings.extend(listed.warnings);

    let existing = existing(conn, name).map_err(db)?;
    let mut todo: Vec<&SessionSummary> = Vec::new();
    for s in &listed.value {
        match existing.get(&s.id.0) {
            Some(sig) if *sig == signature(s) => report.unchanged += 1,
            _ => todo.push(s),
        }
    }

    let total = todo.len();
    for (i, summary) in todo.iter().enumerate() {
        progress(i, total);
        match source.load(&summary.id) {
            Ok(loaded) => {
                report.warnings.extend(loaded.warnings);
                replace(conn, name, summary, &loaded.value).map_err(db)?;
                if existing.contains_key(&summary.id.0) {
                    report.updated += 1;
                } else {
                    report.added += 1;
                }
            }
            Err(e) => {
                report.skipped += 1;
                report.warnings.push(
                    Warning::coded(
                        WarningCode::SessionUnreadable,
                        vec![e.to_string()],
                        format!("could not read the session: {e}"),
                    )
                    .at(summary.id.0.clone()),
                );
            }
        }
    }
    progress(total, total);

    let live: std::collections::HashSet<&str> =
        listed.value.iter().map(|s| s.id.0.as_str()).collect();
    for id in existing.keys().filter(|id| !live.contains(id.as_str())) {
        remove(conn, name, id).map_err(db)?;
        report.removed += 1;
    }
    Ok(report)
}

fn existing(conn: &Connection, name: &str) -> rusqlite::Result<HashMap<String, Signature>> {
    let mut stmt =
        conn.prepare("SELECT id, updated_at, message_count FROM sessions WHERE source = ?1")?;
    let rows = stmt.query_map([name], |r| {
        Ok((
            r.get::<_, String>(0)?,
            (r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?),
        ))
    })?;
    rows.collect()
}

fn remove(conn: &mut Connection, name: &str, id: &str) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    delete(&tx, name, id)?;
    tx.commit()
}

fn delete(tx: &rusqlite::Transaction<'_>, name: &str, id: &str) -> rusqlite::Result<()> {
    // Delete the texts first so the full-text triggers run.
    tx.execute(
        "DELETE FROM texts WHERE session IN (SELECT rowid FROM sessions WHERE source = ?1 AND id = ?2)",
        params![name, id],
    )?;
    tx.execute(
        "DELETE FROM sessions WHERE source = ?1 AND id = ?2",
        params![name, id],
    )?;
    Ok(())
}

/// Replaces one session in a single transaction.
fn replace(
    conn: &mut Connection,
    name: &str,
    summary: &SessionSummary,
    session: &Session,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    delete(&tx, name, &summary.id.0)?;
    let (updated, count) = signature(summary);
    tx.execute(
        "INSERT INTO sessions(source, id, title, cwd, started_at, updated_at, message_count) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            name,
            summary.id.0,
            summary.title,
            summary.cwd,
            summary.started_at.map(|t| t.unix_millis()),
            updated,
            count
        ],
    )?;
    let session_rowid = tx.last_insert_rowid();
    {
        let mut insert = tx.prepare(
            "INSERT INTO texts(session, ord, role, at, body) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (ord, m) in session.messages.iter().enumerate() {
            let role = match m.role {
                Role::User => "user",
                Role::Assistant => "assistant",
                _ => continue,
            };
            let body = m
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text(t) if !t.trim().is_empty() => Some(t.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            if body.is_empty() {
                continue;
            }
            insert.execute(params![
                session_rowid,
                i64::try_from(ord).unwrap_or(i64::MAX),
                role,
                m.timestamp.map(|t| t.unix_millis()),
                body
            ])?;
        }
    }
    tx.commit()
}
