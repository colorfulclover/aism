//! `aism import`: write a session into Claude Code's storage (ADR-0017, ADR-0018).

use std::fs;
use std::io::Write;
use std::path::Path;

use aism_backup::{BackupMeta, BackupStore, ImportEntry, ImportedFile, Reason, Root};
use aism_core::{RenderOptions, Session, SessionSink};
use aism_export::read_json;
use aism_source_claude::ClaudeSink;

use crate::commands::backup::store_for;
use crate::commands::export;
use crate::env::Env;
use crate::messages::Msg;
use crate::output::{Reporter, backup_error, core_error};
use crate::sources::{self, Dirs};
use crate::terminal::{Answer, Terminal, confirm};

pub struct Request<'a> {
    pub id: Option<&'a str>,
    pub from_json: Option<&'a Path>,
    pub cwd: Option<&'a str>,
    pub new_id: bool,
    pub force: bool,
    pub yes: bool,
    pub dry_run: bool,
}

pub fn run(
    env: &Env,
    dirs: &Dirs,
    selected: Option<&str>,
    req: &Request<'_>,
    term: &mut Terminal<'_>,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let session = match input_session(env, dirs, selected, req, rep) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let cwd = req
        .cwd
        .map(str::to_string)
        .or_else(|| session.summary.cwd.clone())
        .filter(|c| !c.is_empty());
    let Some(cwd) = cwd else {
        rep.error(Msg::ErrNeedCwd);
        return crate::EXIT_USAGE;
    };

    let root_dir = match sources::claude_root(env, dirs) {
        Ok(found) => {
            rep.warnings(&found.warnings);
            found.value
        }
        Err(e) => {
            rep.error(core_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    let root = match Root::new(&root_dir) {
        Ok(r) => r,
        Err(_) => {
            rep.error(Msg::ErrNoClaudeDir(root_dir.display().to_string()));
            return crate::EXIT_ERROR;
        }
    };

    let options = RenderOptions::new().with_cwd(cwd).with_new_id(req.new_id);
    let rendered = match ClaudeSink.render(&session, &options) {
        Ok(c) => {
            rep.warnings(&c.warnings);
            c.value
        }
        Err(e) => {
            rep.error(core_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    let Some(file) = rendered.files.first() else {
        rep.error(Msg::ErrParse("nothing to write".into()));
        return crate::EXIT_ERROR;
    };
    let target = match root.join(&file.relative_path) {
        Ok(p) => p,
        Err(e) => {
            rep.error(backup_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    let exists = fs::symlink_metadata(&target).is_ok();
    if exists && !req.force {
        rep.error(Msg::ErrAlreadyImported(target.display().to_string()));
        return crate::EXIT_ERROR;
    }

    rep.notice(Msg::PlanImport {
        session: rendered.session_id.0.clone(),
        messages: session.active_messages().count(),
    });
    rep.notice(Msg::PlanWrite {
        path: target.display().to_string(),
        replace: exists,
    });
    if req.dry_run {
        rep.notice(Msg::DryRun);
        return crate::EXIT_OK;
    }
    match confirm(term, req.yes, rep) {
        Answer::Yes => {}
        Answer::No => {
            rep.notice(Msg::Aborted);
            return crate::EXIT_ERROR;
        }
        Answer::Unavailable => {
            rep.error(Msg::ErrConfirmNeeded);
            return crate::EXIT_ERROR;
        }
    }

    let store = store_for(env);
    let written = if exists {
        let Some(store) = store.as_ref() else {
            rep.error(Msg::ErrNoBackupDir);
            return crate::EXIT_ERROR;
        };
        let meta = BackupMeta {
            reason: Reason::PreForceImport,
            source: "claude".into(),
            session_id: rendered.session_id.0.clone(),
            root_kind: "claude-projects".into(),
        };
        aism_backup::replace(&root, &rendered.files, store, meta)
    } else {
        aism_backup::write_new(&root, &rendered.files)
    };
    let report = match written {
        Ok(r) => r,
        Err(e) => {
            rep.error(backup_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    if let Some(b) = &report.backup {
        rep.notice(Msg::BackedUpFirst(b.0.clone()));
    }
    record(store.as_ref(), &session, &rendered, rep);
    rep.notice(Msg::Imported {
        id: rendered.session_id.0.clone(),
        path: target.display().to_string(),
    });
    // The new id is the data; a script can read it from standard output.
    let _ = writeln!(out, "{}", rendered.session_id.0);
    crate::EXIT_OK
}

/// Writes the import record. The files are already written, so a failure is a warning.
fn record(
    store: Option<&BackupStore>,
    session: &Session,
    rendered: &aism_core::Rendered,
    rep: &mut Reporter<'_>,
) {
    let Some(store) = store else { return };
    let entry = ImportEntry {
        imported_at: aism_core::Timestamp::from_unix_millis(now_millis()).to_rfc3339(),
        from_source: "aism".into(),
        from_id: session.summary.id.0.clone(),
        to_tool: "claude".into(),
        to_id: rendered.session_id.0.clone(),
        files: rendered
            .files
            .iter()
            .map(|f| ImportedFile {
                relative_path: relative_string(&f.relative_path),
                sha256: aism_backup::sha256_hex(&f.bytes),
            })
            .collect(),
    };
    if let Err(e) = store.record_import(entry) {
        rep.warn(backup_error(&e));
    }
}

fn relative_string(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The session to import: from a JSON file, or by id from any readable tool.
fn input_session(
    env: &Env,
    dirs: &Dirs,
    selected: Option<&str>,
    req: &Request<'_>,
    rep: &mut Reporter<'_>,
) -> Result<Session, u8> {
    if let Some(path) = req.from_json {
        let bytes: Vec<u8> = match fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                rep.error(Msg::ErrIo(format!("{}: {e}", path.display())));
                return Err(crate::EXIT_ERROR);
            }
        };
        return match read_json(&bytes[..]) {
            Ok(c) => {
                rep.warnings(&c.warnings);
                Ok(c.value)
            }
            Err(e) => {
                rep.error(core_error(&e));
                Err(crate::EXIT_ERROR)
            }
        };
    }
    let Some(id) = req.id else {
        rep.usage(Msg::UsageMissingArg("<ID>".into()));
        return Err(crate::EXIT_USAGE);
    };
    let selection = sources::open(env, dirs, selected, rep)?;
    export::load(&selection, id, rep)
}
