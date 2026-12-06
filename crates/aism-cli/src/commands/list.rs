use std::io::Write;

use aism_core::{SessionSource, SessionSummary, Timestamp};
use serde::Serialize;

use crate::args::ListFormat;
use crate::messages::Msg;
use crate::output::{Reporter, core_error};
use crate::table;

const TITLE_WIDTH: usize = 60;

pub fn run(
    source: &dyn SessionSource,
    format: ListFormat,
    limit: Option<usize>,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let listed = match source.list() {
        Ok(c) => c,
        Err(e) => {
            rep.error(core_error(&e));
            return 1;
        }
    };
    rep.warnings(&listed.warnings);
    let mut sessions = listed.value;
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

fn minutes(t: Timestamp) -> String {
    t.to_rfc3339()
        .chars()
        .take(16)
        .collect::<String>()
        .replace('T', " ")
}

fn table_text(sessions: &[SessionSummary], rep: &Reporter<'_>) -> String {
    let l = rep.lang;
    let header = [
        Msg::ColId.render(l),
        Msg::ColUpdated.render(l),
        Msg::ColMessages.render(l),
        Msg::ColTitle.render(l),
    ];
    let rows: Vec<[String; 4]> = sessions
        .iter()
        .map(|s| {
            [
                s.id.0.chars().take(8).collect(),
                s.updated_at.map(minutes).unwrap_or_else(|| "-".into()),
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
    table::render(header, &rows)
}

#[derive(Serialize)]
struct ListJson<'a> {
    schema_version: u32,
    sessions: Vec<SessionJson<'a>>,
}

#[derive(Serialize)]
struct SessionJson<'a> {
    id: &'a str,
    title: Option<&'a str>,
    cwd: Option<&'a str>,
    git_branch: Option<&'a str>,
    started_at: Option<String>,
    updated_at: Option<String>,
    message_count: Option<usize>,
}

fn json_text(sessions: &[SessionSummary]) -> String {
    let doc = ListJson {
        schema_version: 1,
        sessions: sessions
            .iter()
            .map(|s| SessionJson {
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
