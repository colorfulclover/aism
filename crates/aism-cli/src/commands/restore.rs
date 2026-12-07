//! `aism restore`: put a backup back (ADR-0019).

use aism_backup::{BackupStore, RestoreOptions, Root};

use crate::commands::backup::{resolve_error, store_for};
use crate::env::Env;
use crate::messages::Msg;
use crate::output::{Reporter, backup_error, core_error};
use crate::sources::{self, Dirs};
use crate::terminal::{Answer, Terminal, confirm};

pub struct Request<'a> {
    pub backup: &'a str,
    pub force: bool,
    pub yes: bool,
    pub dry_run: bool,
}

pub fn run(
    env: &Env,
    dirs: &Dirs,
    req: &Request<'_>,
    term: &mut Terminal<'_>,
    rep: &mut Reporter<'_>,
) -> u8 {
    let Some(store) = store_for(env) else {
        rep.error(Msg::ErrNoBackupDir);
        return crate::EXIT_ERROR;
    };
    let id = match store.resolve(req.backup) {
        Ok(id) => id,
        Err(e) => {
            rep.error(resolve_error(&e, req.backup));
            return crate::EXIT_ERROR;
        }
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
    plan_and_restore(&store, &id, &root, req, term, rep)
}

fn plan_and_restore(
    store: &BackupStore,
    id: &aism_backup::BackupId,
    root: &Root,
    req: &Request<'_>,
    term: &mut Terminal<'_>,
    rep: &mut Reporter<'_>,
) -> u8 {
    // First look only: nothing is written.
    let plan = match store.restore(
        id,
        root,
        RestoreOptions {
            force: req.force,
            dry_run: true,
        },
    ) {
        Ok(p) => p,
        Err(e) => {
            rep.error(backup_error(&e));
            return crate::EXIT_ERROR;
        }
    };
    for p in &plan.unchanged {
        rep.notice(Msg::PlanUnchangedFile(p.display().to_string()));
    }
    for p in &plan.restored {
        if plan.conflicts.contains(p) {
            rep.notice(Msg::PlanConflictFile(p.display().to_string()));
        } else {
            rep.notice(Msg::PlanRestoreFile(p.display().to_string()));
        }
    }
    if plan.restored.is_empty() {
        rep.notice(Msg::NothingToRestore);
        return crate::EXIT_OK;
    }
    if !plan.conflicts.is_empty() && !req.force {
        let paths = plan.conflicts.iter().map(|p| p.display().to_string());
        rep.error(Msg::ErrFilesExist(paths.collect()));
        return crate::EXIT_ERROR;
    }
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
    match store.restore(
        id,
        root,
        RestoreOptions {
            force: req.force,
            dry_run: false,
        },
    ) {
        Ok(done) => {
            rep.notice(Msg::Restored {
                restored: done.restored.len(),
                unchanged: done.unchanged.len(),
                backup: done.pre_restore_backup.map(|b| b.0),
            });
            crate::EXIT_OK
        }
        Err(e) => {
            rep.error(backup_error(&e));
            crate::EXIT_ERROR
        }
    }
}
