//! `aism index`, and the update that `aism search` runs first.

use std::path::{Path, PathBuf};

use aism_index::{Index, SyncReport};

use crate::config;
use crate::env::Env;
use crate::messages::Msg;
use crate::output::{Reporter, core_error};
use crate::sources::{Opened, Selection};

/// Progress is reported every this many sessions.
const PROGRESS_EVERY: usize = 10;

/// Where the index file goes, after checking it is not inside a tool's data.
pub fn index_path(env: &Env, protected: &[PathBuf], rep: &mut Reporter<'_>) -> Result<PathBuf, u8> {
    let Some(dir) = config::data_dir(env) else {
        rep.error(Msg::ErrNoDataDir);
        return Err(crate::EXIT_ERROR);
    };
    let path = dir.join("index.db");
    if protected
        .iter()
        .any(|root| super::export::is_inside(&path, root))
    {
        rep.error(Msg::ErrIndexInsideSource(path.display().to_string()));
        return Err(crate::EXIT_ERROR);
    }
    Ok(path)
}

pub fn run(
    env: &Env,
    selection: &Selection,
    rebuild: bool,
    clear: bool,
    rep: &mut Reporter<'_>,
) -> u8 {
    let path = match index_path(env, &selection.protected, rep) {
        Ok(p) => p,
        Err(code) => return code,
    };
    if clear {
        return match Index::clear(&path) {
            Ok(()) => {
                rep.info(Msg::IndexCleared(path.display().to_string()));
                crate::EXIT_OK
            }
            Err(e) => {
                rep.error(core_error(&e));
                crate::EXIT_ERROR
            }
        };
    }
    if rebuild && let Err(e) = Index::clear(&path) {
        rep.error(core_error(&e));
        return crate::EXIT_ERROR;
    }
    match update(&path, selection, rep) {
        Ok(failed) if failed > 0 => crate::EXIT_ERROR,
        Ok(_) => crate::EXIT_OK,
        Err(code) => code,
    }
}

/// Opens the index and brings the selected tools up to date. Returns how many
/// tools could not be listed (their rows are untouched).
pub fn update(path: &Path, selection: &Selection, rep: &mut Reporter<'_>) -> Result<usize, u8> {
    let opened = match Index::open(path) {
        Ok(o) => o,
        Err(e) => {
            rep.error(core_error(&e));
            return Err(crate::EXIT_ERROR);
        }
    };
    rep.warnings(&opened.warnings);
    let mut index = opened.index;
    let mut failed = 0;
    for tool in &selection.opened {
        match sync_tool(&mut index, tool, rep) {
            Ok(report) => {
                rep.warnings(&report.warnings);
                rep.info(Msg::IndexSynced {
                    tool: tool.name.to_string(),
                    added: report.added,
                    updated: report.updated,
                    removed: report.removed,
                    unchanged: report.unchanged,
                    skipped: report.skipped,
                });
            }
            Err(e) => {
                failed += 1;
                rep.error(core_error(&e));
            }
        }
    }
    Ok(failed)
}

fn sync_tool(
    index: &mut Index,
    tool: &Opened,
    rep: &mut Reporter<'_>,
) -> aism_core::Result<SyncReport> {
    let name = tool.name;
    index.sync(name, tool.source.as_ref(), &mut |done, total| {
        if total > 0 && done > 0 && done < total && done % PROGRESS_EVERY == 0 {
            rep.info(Msg::IndexProgress {
                tool: name.to_string(),
                done,
                total,
            });
        }
    })
}
