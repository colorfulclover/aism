use std::cmp::Reverse;
use std::io::Write;

use aism_core::{SessionSummary, Timestamp};
use serde::Serialize;

use crate::args::ListFormat;
use crate::messages::Msg;
use crate::output::{Reporter, core_error};
use crate::sources::Opened;
use crate::table;

const TITLE_WIDTH: usize = 60;

struct Row {
    source: &'static str,
    summary: SessionSummary,
}

pub fn run(
    sources: &[Opened],
    format: ListFormat,
    limit: Option<usize>,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let mut sessions: Vec<Row> = Vec::new();
    for opened in sources {
        match opened.source.list() {
            Ok(c) => {
                rep.warnings(&c.warnings);
                sessions.extend(c.value.into_iter().map(|summary| Row {
                    source: opened.name,
                    summary,
                }));
            }
            Err(e) => {
                rep.error(core_error(&e));
                return 1;
            }
        }
    }
    sessions.sort_by(|a, b| {
        (Reverse(a.summary.updated_at), a.source, &a.summary.id.0).cmp(&(
            Reverse(b.summary.updated_at),
            b.source,
            &b.summary.id.0,
        ))
    });
    if let Some(n) = limit {
        sessions.truncate(n);
    }
    let text = match format {
        ListFormat::Json => json_text(&sessions),
        ListFormat::Table => {
            if sessions.is_empty() {
                rep.info(Msg::NoSessions);
            }
            table_text(&sessions, rep)
        }
    };
    crate::finish_write(out.write_all(text.as_bytes()), rep)
}

fn table_text(sessions: &[Row], rep: &Reporter<'_>) -> String {
    let l = rep.lang;
    let header = vec![
        Msg::ColSource.render(l),
        Msg::ColId.render(l),
        Msg::ColUpdated.render(l),
        Msg::ColMessages.render(l),
        Msg::ColTitle.render(l),
    ];
    let rows: Vec<Vec<String>> = sessions
        .iter()
        .map(|r| {
            let s = &r.summary;
            vec![
                r.source.to_string(),
                s.id.0.chars().take(8).collect(),
                s.updated_at
                    .map(table::minutes)
                    .unwrap_or_else(|| "-".into()),
                s.message_count
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".into()),
                s.title
                    .as_deref()
                    .map(|t| table::clip(t, TITLE_WIDTH))
                    .unwrap_or_else(|| "-".into()),
            ]
        })
        .collect();
    table::render(header, &rows, &[3])
}

#[derive(Serialize)]
struct ListJson<'a> {
    schema_version: u32,
    sessions: Vec<SessionJson<'a>>,
}

#[derive(Serialize)]
struct SessionJson<'a> {
    source: &'a str,
    id: &'a str,
    title: Option<&'a str>,
    cwd: Option<&'a str>,
    git_branch: Option<&'a str>,
    started_at: Option<String>,
    updated_at: Option<String>,
    message_count: Option<usize>,
}

fn json_text(sessions: &[Row]) -> String {
    let doc = ListJson {
        schema_version: 1,
        sessions: sessions
            .iter()
            .map(|r| (r.source, &r.summary))
            .map(|(source, s)| SessionJson {
                source,
                id: &s.id.0,
                title: s.title.as_deref(),
                cwd: s.cwd.as_deref(),
                git_branch: s.git_branch.as_deref(),
                started_at: s.started_at.map(Timestamp::to_rfc3339),
                updated_at: s.updated_at.map(Timestamp::to_rfc3339),
                message_count: s.message_count,
            })
            .collect(),
    };
    let mut text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    text.push('\n');
    text
}
