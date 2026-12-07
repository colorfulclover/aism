//! `aism backup create | list | verify` (ADR-0019).

use std::io::Write;

use aism_backup::{BackupMeta, BackupStore, Reason, Root};
use aism_core::SessionId;
use aism_source_claude::ClaudeCodeSource;
use serde::Serialize;

use crate::args::{BackupAction, ListFormat};
use crate::commands::export;
use crate::env::Env;
use crate::messages::Msg;
use crate::output::{Reporter, backup_error, core_error};
use crate::sources::{self, Dirs};
use crate::table;

/// Where aism keeps backups, or `None` when no data directory can be decided.
pub fn store_for(env: &Env) -> Option<BackupStore> {
    aism_backup::data_dir(&|k| env.get(k).map(str::to_string), cfg!(windows)).map(BackupStore::new)
}

pub fn run(
    action: &BackupAction,
    env: &Env,
    dirs: &Dirs,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let Some(store) = store_for(env) else {
        rep.error(Msg::ErrNoBackupDir);
        return crate::EXIT_ERROR;
    };
    match action {
        BackupAction::Create { id } => create(&store, id, env, dirs, out, rep),
        BackupAction::List { format } => list(&store, *format, out, rep),
        BackupAction::Verify { id } => verify(&store, id, rep),
    }
}

fn create(
    store: &BackupStore,
    prefix: &str,
    env: &Env,
    dirs: &Dirs,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    // Backups are of Claude Code's own files, whatever `--source` says.
    let selection = match sources::open(env, dirs, Some("claude"), rep) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let id = match export::resolve(&selection, prefix, rep) {
        Ok((_, id)) => id,
        Err(code) => return code,
    };
    let root_dir = match sources::claude_root(env, dirs) {
        Ok(found) => found.value,
        Err(e) => {
            rep.error(core_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    let files = match ClaudeCodeSource::new(&root_dir).session_files(&SessionId(id.0.clone())) {
        Ok(f) => f,
        Err(e) => {
            rep.error(core_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    let root = match Root::new(&root_dir) {
        Ok(r) => r,
        Err(e) => {
            rep.error(backup_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    let meta = BackupMeta {
        reason: Reason::Manual,
        source: "claude".into(),
        session_id: id.0.clone(),
        root_kind: "claude-projects".into(),
    };
    match store.create(&root, &files, meta) {
        Ok(backup) => {
            let bytes = store
                .manifest(&backup)
                .map(|m| m.files.iter().map(|f| f.size).sum())
                .unwrap_or(0);
            rep.notice(Msg::BackupCreated {
                id: backup.0.clone(),
                files: files.len(),
                bytes,
            });
            let _ = writeln!(out, "{}", backup.0);
            crate::EXIT_OK
        }
        Err(e) => {
            rep.error(backup_error(&e));
            crate::EXIT_ERROR
        }
    }
}

#[derive(Serialize)]
struct ListDoc {
    schema_version: u32,
    backups: Vec<ListRow>,
}

#[derive(Serialize)]
struct ListRow {
    id: String,
    created_at: String,
    reason: &'static str,
    source: String,
    session_id: String,
    files: usize,
    size: u64,
}

fn list(
    store: &BackupStore,
    format: ListFormat,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let listing = match store.list() {
        Ok(l) => l,
        Err(e) => {
            rep.error(backup_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    rep.warnings(&listing.warnings);
    let text = match format {
        ListFormat::Json => {
            let doc = ListDoc {
                schema_version: 1,
                backups: listing
                    .value
                    .iter()
                    .map(|b| ListRow {
                        id: b.id.0.clone(),
                        created_at: b.created_at.clone(),
                        reason: b.reason.as_str(),
                        source: b.source.clone(),
                        session_id: b.session_id.clone(),
                        files: b.files,
                        size: b.size,
                    })
                    .collect(),
            };
            let mut s = serde_json::to_string_pretty(&doc).unwrap_or_default();
            s.push('\n');
            s
        }
        ListFormat::Table => {
            if listing.value.is_empty() {
                rep.info(Msg::NoBackups);
            }
            let header = [
                Msg::ColBackup,
                Msg::ColCreated,
                Msg::ColReason,
                Msg::ColFiles,
                Msg::ColSize,
            ]
            .map(|m| m.render(rep.lang))
            .to_vec();
            let rows: Vec<Vec<String>> = listing
                .value
                .iter()
                .map(|b| {
                    vec![
                        b.id.0.clone(),
                        b.created_at
                            .chars()
                            .take(16)
                            .collect::<String>()
                            .replace('T', " "),
                        b.reason.as_str().to_string(),
                        b.files.to_string(),
                        b.size.to_string(),
                    ]
                })
                .collect();
            table::render(header, &rows, &[3, 4])
        }
    };
    crate::finish_write(out.write_all(text.as_bytes()), rep)
}

fn verify(store: &BackupStore, prefix: &str, rep: &mut Reporter<'_>) -> u8 {
    let id = match store.resolve(prefix) {
        Ok(id) => id,
        Err(e) => {
            rep.error(resolve_error(&e, prefix));
            return crate::EXIT_ERROR;
        }
    };
    match store.verify(&id) {
        Ok(report) if report.is_ok() => {
            rep.notice(Msg::VerifyOk {
                id: id.0,
                files: report.checked,
            });
            crate::EXIT_OK
        }
        Ok(report) => {
            for p in report.problems {
                rep.notice(Msg::VerifyProblem(p));
            }
            rep.error(Msg::ErrVerifyFailed(id.0));
            crate::EXIT_ERROR
        }
        Err(e) => {
            rep.error(backup_error(&e));
            crate::EXIT_ERROR
        }
    }
}

/// An ambiguous prefix needs the prefix the user typed in the message.
pub(crate) fn resolve_error(e: &aism_backup::Error, prefix: &str) -> Msg {
    match backup_error(e) {
        Msg::ErrAmbiguousBackup { candidates, .. } => Msg::ErrAmbiguousBackup {
            prefix: prefix.to_string(),
            candidates,
        },
        other => other,
    }
}
