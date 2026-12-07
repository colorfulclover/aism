//! Writing warnings and errors to the error stream.

use std::io::Write;

use aism_core::{Error, Warning};
use aism_export::Language;

use crate::messages::Msg;

/// Warnings shown by default before the rest is summarized.
const DEFAULT_WARNING_LIMIT: usize = 5;

pub struct Reporter<'a> {
    pub lang: Language,
    pub quiet: bool,
    pub verbose: bool,
    err: &'a mut dyn Write,
}

impl<'a> Reporter<'a> {
    pub fn new(lang: Language, quiet: bool, verbose: bool, err: &'a mut dyn Write) -> Self {
        Reporter {
            lang,
            quiet,
            verbose,
            err,
        }
    }

    fn line(&mut self, text: String) {
        // A closed error stream must not change the result.
        let _ = writeln!(self.err, "{text}");
    }

    pub fn info(&mut self, msg: Msg) {
        if !self.quiet {
            let text = msg.render(self.lang);
            self.line(text);
        }
    }

    /// A line the user needs even with `--quiet` (a plan, a prompt, a result of a write).
    pub fn notice(&mut self, msg: Msg) {
        let text = msg.render(self.lang);
        self.line(text);
    }

    /// A question without a line break, so the answer follows on the same line.
    pub fn prompt(&mut self, msg: Msg) {
        let text = msg.render(self.lang);
        let _ = write!(self.err, "{text}");
        let _ = self.err.flush();
    }

    pub fn warn(&mut self, msg: Msg) {
        if self.quiet {
            return;
        }
        let text = format!(
            "{}{}",
            Msg::LabelWarning.render(self.lang),
            msg.render(self.lang)
        );
        self.line(text);
    }

    pub fn warnings(&mut self, warnings: &[Warning]) {
        if self.quiet {
            return;
        }
        let shown = if self.verbose {
            warnings.len()
        } else {
            warnings.len().min(DEFAULT_WARNING_LIMIT)
        };
        for w in &warnings[..shown] {
            let body = Msg::Warning {
                code: w.code,
                args: w.args.clone(),
                fallback: w.message.clone(),
            }
            .render(self.lang);
            let text = match &w.location {
                Some(l) => format!("{body} ({l})"),
                None => body,
            };
            self.line(format!("{}{text}", Msg::LabelWarning.render(self.lang)));
        }
        if shown < warnings.len() {
            self.warn(Msg::MoreWarnings(warnings.len() - shown));
        }
    }

    pub fn error(&mut self, msg: Msg) {
        let text = format!(
            "{}{}",
            Msg::LabelError.render(self.lang),
            msg.render(self.lang)
        );
        self.line(text);
    }

    /// A usage error followed by the hint. Never silenced by `--quiet`.
    pub fn usage(&mut self, msg: Msg) {
        self.error(msg);
        let hint = Msg::UsageHint.render(self.lang);
        self.line(hint);
    }
}

pub fn core_error(e: &Error) -> Msg {
    match e {
        Error::Io(e) => Msg::ErrIo(e.to_string()),
        Error::NotFound(id) => Msg::ErrNotFound(id.clone()),
        Error::Parse(d) => Msg::ErrParse(d.clone()),
        other => Msg::ErrParse(other.to_string()),
    }
}

/// Maps an error from `aism-backup` to a message.
pub fn backup_error(e: &aism_backup::Error) -> Msg {
    use aism_backup::Error as E;
    let paths = |v: &[std::path::PathBuf]| v.iter().map(|p| p.display().to_string()).collect();
    match e {
        E::Io(e) => Msg::ErrIo(e.to_string()),
        E::OutsideRoot(p) => Msg::ErrOutsideRoot(p.display().to_string()),
        E::AlreadyExists(p) => Msg::ErrFilesExist(paths(p)),
        E::NotFound(p) => Msg::ErrFileMissing(p.display().to_string()),
        E::Corrupt(d) => Msg::ErrBackupDamaged(d.clone()),
        E::UnsupportedVersion(v) => Msg::ErrBackupVersion(*v),
        E::Unstable(p) => Msg::ErrUnstable(p.display().to_string()),
        E::NoSuchBackup(id) => Msg::ErrNoSuchBackup(id.clone()),
        E::Ambiguous(c) => Msg::ErrAmbiguousBackup {
            prefix: String::new(),
            candidates: c.clone(),
        },
        E::RollbackIncomplete {
            cause,
            left,
            backup,
        } => Msg::ErrRollback {
            cause: cause.clone(),
            left: paths(left),
            backup: backup.clone(),
        },
        other => Msg::ErrIo(other.to_string()),
    }
}
