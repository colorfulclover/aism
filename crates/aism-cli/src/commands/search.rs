use std::io::Write;
use std::path::PathBuf;

use aism_core::Role;
use aism_index::{Hit, Index, Query};
use serde::Serialize;

use crate::args::ListFormat;
use crate::env::Env;
use crate::messages::Msg;
use crate::output::{Reporter, core_error};
use crate::sources::Selection;
use crate::table;

use super::index::{index_path, update};

pub struct Request<'a> {
    pub terms: &'a [String],
    pub limit: usize,
    pub format: ListFormat,
    pub no_update: bool,
    /// The tool the user asked for with `--source`, if any.
    pub source: Option<&'a str>,
}

pub fn run(
    env: &Env,
    selection: &Selection,
    req: &Request<'_>,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let path: PathBuf = match index_path(env, &selection.protected, rep) {
        Ok(p) => p,
        Err(code) => return code,
    };
    if !req.no_update {
        // A tool that cannot be listed keeps its old rows and is reported; the search still runs.
        if let Err(code) = update(&path, selection, rep) {
            return code;
        }
    }
    let opened = match Index::open(&path) {
        Ok(o) => o,
        Err(e) => {
            rep.error(core_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    if req.no_update {
        rep.warnings(&opened.warnings);
    }
    let index = opened.index;
    let mut query = Query::new(req.terms.to_vec()).with_limit(req.limit);
    if let Some(source) = req.source {
        query = query.with_source(source);
    }
    let hits = match index.search(&query) {
        Ok(h) => h,
        Err(e) => {
            rep.error(core_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    if hits.is_empty() {
        let empty = index.counts().map(|c| c.sessions == 0).unwrap_or(false);
        rep.info(if empty {
            Msg::IndexEmptyHint
        } else {
            Msg::NoHits
        });
    }
    let text = match req.format {
        ListFormat::Json => json_text(&hits),
        ListFormat::Table => table_text(&hits, rep),
    };
    crate::finish_write(out.write_all(text.as_bytes()), rep)
}

fn role_label(role: Role, rep: &Reporter<'_>) -> String {
    match role {
        Role::User => Msg::RoleUser.render(rep.lang),
        _ => Msg::RoleAssistant.render(rep.lang),
    }
}

fn table_text(hits: &[Hit], rep: &Reporter<'_>) -> String {
    let l = rep.lang;
    let header = vec![
        Msg::ColSource.render(l),
        Msg::ColId.render(l),
        Msg::ColTime.render(l),
        Msg::ColRole.render(l),
        Msg::ColSnippet.render(l),
    ];
    let rows: Vec<Vec<String>> = hits
        .iter()
        .map(|h| {
            vec![
                h.source.clone(),
                h.id.0.chars().take(8).collect(),
                h.at.map(table::minutes).unwrap_or_else(|| "-".into()),
                role_label(h.role, rep),
                h.snippet.clone(),
            ]
        })
        .collect();
    table::render(header, &rows, &[])
}

#[derive(Serialize)]
struct SearchJson<'a> {
    schema_version: u32,
    hits: Vec<HitJson<'a>>,
}

#[derive(Serialize)]
struct HitJson<'a> {
    source: &'a str,
    id: &'a str,
    title: Option<&'a str>,
    index: usize,
    role: &'static str,
    at: Option<String>,
    snippet: &'a str,
}

fn json_text(hits: &[Hit]) -> String {
    let doc = SearchJson {
        schema_version: 1,
        hits: hits
            .iter()
            .map(|h| HitJson {
                source: &h.source,
                id: &h.id.0,
                title: h.title.as_deref(),
                index: h.index,
                role: if h.role == Role::User {
                    "user"
                } else {
                    "assistant"
                },
                at: h.at.map(aism_core::Timestamp::to_rfc3339),
                snippet: &h.snippet,
            })
            .collect(),
    };
    let mut text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    text.push('\n');
    text
}
