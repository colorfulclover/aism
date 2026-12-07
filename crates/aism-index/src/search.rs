//! Searching the index (ADR-0013).

use aism_core::{Result, Role, SessionId, Timestamp};
use rusqlite::{Connection, params_from_iter, types::Value};

use crate::error::db;
use crate::snippet;
use crate::{Hit, Query};

/// Terms shorter than this cannot use the trigram index.
const MIN_FTS_CHARS: usize = 3;

pub(crate) fn run(conn: &Connection, q: &Query) -> Result<Vec<Hit>> {
    let terms: Vec<String> = q
        .terms
        .iter()
        .flat_map(|t| t.split_whitespace().map(str::to_string))
        .collect();
    if terms.is_empty() || q.limit == 0 {
        return Ok(Vec::new());
    }
    let mut sql = String::from(
        "SELECT s.source, s.id, s.title, t.ord, t.role, t.at, t.body \
         FROM texts t JOIN sessions s ON s.rowid = t.session WHERE 1=1",
    );
    let mut params: Vec<Value> = Vec::new();

    let long: Vec<&String> = terms
        .iter()
        .filter(|t| t.chars().count() >= MIN_FTS_CHARS)
        .collect();
    if !long.is_empty() {
        let match_expr = long
            .iter()
            .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        sql.push_str(" AND t.rowid IN (SELECT rowid FROM texts_fts WHERE texts_fts MATCH ?)");
        params.push(Value::Text(match_expr));
    }
    for t in terms.iter().filter(|t| t.chars().count() < MIN_FTS_CHARS) {
        sql.push_str(" AND t.body LIKE ? ESCAPE '\\'");
        params.push(Value::Text(format!("%{}%", escape_like(t))));
    }
    if let Some(source) = &q.source {
        sql.push_str(" AND s.source = ?");
        params.push(Value::Text(source.clone()));
    }
    sql.push_str(" ORDER BY s.updated_at DESC, s.source, s.id, t.ord LIMIT ?");
    params.push(Value::Integer(i64::try_from(q.limit).unwrap_or(i64::MAX)));

    let mut stmt = conn.prepare(&sql).map_err(db)?;
    let rows = stmt
        .query_map(params_from_iter(params), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, String>(6)?,
            ))
        })
        .map_err(db)?;
    let mut hits = Vec::new();
    for row in rows {
        let (source, id, title, ord, role, at, body) = row.map_err(db)?;
        hits.push(Hit {
            source,
            id: SessionId(id),
            title,
            index: usize::try_from(ord).unwrap_or(0),
            role: if role == "user" {
                Role::User
            } else {
                Role::Assistant
            },
            at: at.map(Timestamp::from_unix_millis),
            snippet: snippet::make(&body, &terms),
        });
    }
    Ok(hits)
}

fn escape_like(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
