use super::Msg;
use crate::config::LangSource;

pub fn render(msg: &Msg) -> String {
    match msg {
        Msg::LabelError => "error: ".into(),
        Msg::LabelWarning => "warning: ".into(),
        Msg::UsageUnknownArg(a) => format!("unknown option or argument: {a}"),
        Msg::UsageInvalidValue { arg, value } => format!("invalid value {value:?} for {arg}"),
        Msg::UsageMissingArg(a) => format!("missing required argument: {a}"),
        Msg::UsageUnknownCommand(c) => format!("unknown command: {c}"),
        Msg::UsageMissingCommand => "a command is required".into(),
        Msg::UsageConflict(a) => format!("options cannot be used together: {a}"),
        Msg::UsageUnknownSource { value, valid } => {
            format!("unknown tool {value:?} (use one of: {valid})")
        }
        Msg::UsageInvalidLang(v) => format!("unsupported language {v:?} (use ja or en)"),
        Msg::UsageGeneric(d) => format!("invalid usage: {d}"),
        Msg::UsageHint => "Run `aism --help` for usage.".into(),
        Msg::Warning { fallback, .. } => fallback.clone(),
        Msg::MoreWarnings(n) => format!("... and {n} more warnings (use -v to show all)"),
        Msg::ConfigBroken { path, detail } => {
            format!("ignored the config file {path}: {detail}")
        }
        Msg::ErrNotFound(id) => format!("session not found: {id}"),
        Msg::ErrAmbiguous {
            prefix,
            candidates,
            more,
        } => {
            let mut s = format!(
                "{prefix:?} matches several sessions: {}",
                candidates.join(", ")
            );
            if *more > 0 {
                s.push_str(&format!(" (and {more} more)"));
            }
            s
        }
        Msg::ErrConfigBroken { path, detail } => {
            format!("the config file {path} is not valid and was left unchanged: {detail}")
        }
        Msg::ErrNoConfigDir => {
            "cannot decide where the config file goes (set AISM_CONFIG_DIR or HOME)".into()
        }
        Msg::ConfigLanguage { code, source } => {
            let from = match source {
                LangSource::Flag => "--lang",
                LangSource::EnvVar => "AISM_LANG",
                LangSource::ConfigFile => "config file",
                LangSource::Locale => "OS locale",
                LangSource::Default => "default",
            };
            format!("language: {code} ({from})")
        }
        Msg::ConfigFile(Some(p)) => format!("config file: {p}"),
        Msg::ConfigFile(None) => "config file: (location unknown)".into(),
        Msg::ConfigSaved { key, value, path } => format!("saved {key} = {value} in {path}"),
        Msg::ConfigRemoved { key } => format!("removed {key} from the config"),
        Msg::ErrExists(p) => format!("{p} already exists (use --force to overwrite)"),
        Msg::ErrInsideSource(p) => {
            format!("refusing to write inside the source directory: {p}")
        }
        Msg::Exported(p) => format!("wrote {p}"),
        Msg::ErrNeedCwd => "the session has no working directory; give one with --cwd".into(),
        Msg::ErrNoClaudeDir(p) => {
            format!("the Claude Code directory does not exist: {p} (use --claude-dir to name it)")
        }
        Msg::ErrAlreadyImported(p) => format!(
            "already imported: {p} (--force replaces it after a backup; --new-id imports it again as a new session)"
        ),
        Msg::ErrConfirmNeeded => {
            "confirmation is needed, so nothing was written (run again with --yes)".into()
        }
        Msg::ErrNoBackupDir => "cannot decide where backups go (set AISM_DATA_DIR or HOME)".into(),
        Msg::ErrFilesExist(paths) => format!(
            "these files already exist or differ: {} (--force replaces them after a backup)",
            paths.join(", ")
        ),
        Msg::ErrNoSuchBackup(id) => format!("no such backup: {id}"),
        Msg::ErrAmbiguousBackup { prefix, candidates } => format!(
            "{prefix:?} matches several backups: {}",
            candidates.join(", ")
        ),
        Msg::ErrBackupDamaged(d) => format!("the backup is damaged: {d}"),
        Msg::ErrBackupVersion(v) => {
            format!("the backup has schema_version {v}, which this version of aism cannot read")
        }
        Msg::ErrUnstable(p) => format!("{p} kept changing while it was copied; try again"),
        Msg::ErrOutsideRoot(p) => format!("refusing a path outside the Claude Code directory: {p}"),
        Msg::ErrFileMissing(p) => format!("file not found: {p}"),
        Msg::ErrRollback {
            cause,
            left,
            backup,
        } => {
            let mut s = format!(
                "{cause}; the write could not be fully undone, left behind: {}",
                left.join(", ")
            );
            if let Some(b) = backup {
                s.push_str(&format!(" (backup: {b})"));
            }
            s
        }
        Msg::ErrVerifyFailed(id) => format!("backup {id} is damaged"),
        Msg::ConfirmPrompt => "Write these files? [y/N] ".into(),
        Msg::Aborted => "nothing was written".into(),
        Msg::DryRun => "dry run: nothing was written".into(),
        Msg::PlanImport { session, messages } => {
            format!("will import session {session} ({messages} messages)")
        }
        Msg::PlanWrite { path, replace } => {
            if *replace {
                format!("will replace {path} (a backup is made first)")
            } else {
                format!("will create {path}")
            }
        }
        Msg::Imported { id, path } => format!("imported as session {id}: {path}"),
        Msg::BackupCreated { id, files, bytes } => {
            format!("backup {id}: {files} files, {bytes} bytes")
        }
        Msg::BackedUpFirst(id) => format!("the existing file was backed up first: {id}"),
        Msg::ColBackup => "BACKUP".into(),
        Msg::ColCreated => "CREATED (UTC)".into(),
        Msg::ColReason => "REASON".into(),
        Msg::ColFiles => "FILES".into(),
        Msg::ColSize => "BYTES".into(),
        Msg::NoBackups => "no backups".into(),
        Msg::VerifyOk { id, files } => format!("backup {id}: {files} files are intact"),
        Msg::VerifyProblem(d) => format!("problem: {d}"),
        Msg::PlanRestoreFile(p) => format!("will restore {p}"),
        Msg::PlanUnchangedFile(p) => format!("unchanged: {p}"),
        Msg::PlanConflictFile(p) => format!("differs from the backup: {p}"),
        Msg::NothingToRestore => "nothing to restore: every file already matches".into(),
        Msg::Restored {
            restored,
            unchanged,
            backup,
        } => {
            let mut s = format!("restored {restored} files ({unchanged} already matched)");
            if let Some(b) = backup {
                s.push_str(&format!("; the previous state is in backup {b}"));
            }
            s
        }
        Msg::ErrIo(d) => format!("I/O error: {d}"),
        Msg::ErrParse(d) => format!("could not read the data: {d}"),
        Msg::ColSource => "SOURCE".into(),
        Msg::ColId => "ID".into(),
        Msg::ColUpdated => "UPDATED (UTC)".into(),
        Msg::ColMessages => "MESSAGES".into(),
        Msg::ColTitle => "TITLE".into(),
        Msg::NoSessions => "no sessions found".into(),
        Msg::ColTime => "TIME (UTC)".into(),
        Msg::ColRole => "ROLE".into(),
        Msg::ColSnippet => "SNIPPET".into(),
        Msg::RoleUser => "user".into(),
        Msg::RoleAssistant => "assistant".into(),
        Msg::NoHits => "no matches".into(),
        Msg::IndexEmptyHint => "the search index is empty (run `aism index`)".into(),
        Msg::IndexProgress { tool, done, total } => {
            format!("{tool}: read {done} of {total} sessions")
        }
        Msg::IndexSynced {
            tool,
            added,
            updated,
            removed,
            unchanged,
            skipped,
        } => format!(
            "{tool}: {added} added, {updated} updated, {removed} removed, {unchanged} unchanged, {skipped} skipped"
        ),
        Msg::IndexCleared(p) => format!("deleted the search index {p}"),
        Msg::ErrNoDataDir => {
            "cannot decide where the search index goes (set AISM_DATA_DIR or HOME)".into()
        }
        Msg::ErrIndexInsideSource(p) => {
            format!("refusing to put the search index inside a source directory: {p}")
        }
        Msg::Help => HELP.into(),
    }
}

const HELP: &str = "\
aism - AI Session Manager

Usage: aism [OPTIONS] <COMMAND>

Commands:
  list         List sessions, newest first
  show <ID>    Print a session as Markdown
  export <ID>  Export a session to a file or standard output
  import <ID>  Import a session into Claude Code (--from-json FILE: from a JSON file)
  backup create <ID>   Copy the raw files of a Claude Code session
  backup list          List backups
  backup verify <ID>   Check that a backup's copies are intact
  restore <ID>         Put a backup back where it came from
  search <WORD>...  Search the text of all sessions (every word in one message)
  index        Update the search index (--rebuild: build again, --clear: delete it)
  config show                  Show the effective language and where it comes from
  config get language          Print the saved language (nothing if unset)
  config set language <ja|en>  Save the default language
  config unset language        Remove the saved language

<ID> is a session id or any unique prefix of it. Write claude:<ID> or
antigravity:<ID> or cursor:<ID> to name the tool when the same id exists in several tools.

Options for every command:
  --lang <ja|en>      Language of this run
  --source <NAME>     Only one tool: claude, antigravity or cursor (default: all)
  --claude-dir <PATH> Claude Code projects directory
  --antigravity-dir <PATH>  Antigravity CLI data directory
  --cursor-dir <PATH> Cursor CLI directory (~/.cursor)
  --cursor-app-dir <PATH>  Cursor application data directory (the one that holds User/)
  -q, --quiet         Do not show warnings
  -v, --verbose       Show all warnings (default: the first 5)
  -h, --help          Show this help
  -V, --version       Show the version

Options for list:
  --format <table|json>  Output format (default: table)
  --limit <N>            Show at most N sessions

Options for show and export:
  --branches <active|all>               Abandoned branches (default: active for
                                        Markdown, all for JSON)
  --thinking / --no-thinking            Include or leave out thinking blocks
                                        (default: left out for Markdown, included for JSON)
  --tool-detail <omit|summary|full>     Tool calls in Markdown (default: summary)

Options for search:
  --limit <N>      Show at most N matches (default: 20)
  --format <table|json>  Output format (default: table)
  --no-update      Search the index as it is, without updating it first

The search index is a copy of the user and assistant text of your sessions, kept
under $AISM_DATA_DIR (else $XDG_DATA_HOME/aism, ~/.local/share/aism). It is only
readable by you and can be rebuilt at any time. `aism index --clear` deletes it.

Options for export:
  --format <markdown|json|handoff>  Output format (default: markdown). handoff is text to
                            paste into another AI tool's chat (it lists the conversation; it does not summarize)
  --max-chars <N>           Length limit for handoff; the earliest messages are left out
  -o, --output <FILE>       Write to FILE instead of standard output
  --force                   Overwrite an existing FILE

Options for import:
  --from-json <FILE>        Import from aism JSON (export --format json) instead of <ID>
  --to <claude>             Where to import (default: claude; the only one in v0.1.0)
  --cwd <PATH>              Working directory of the imported session (default: the original; required if none)
  --new-id                  Give the imported session a new id (default: derived from the original id)
  --force                   Replace an already imported file, after backing it up
  -y, --yes                 Do not ask for confirmation before writing
  --dry-run                 Write nothing; show where files would go
  The active branch is imported; thinking and system messages are not written.
  Claude Code's own storage format is not documented; resuming an imported session is not yet confirmed (see the README).

Options for backup list:
  --format <table|json>     Output format (default: table)

Options for restore:
  --force                   Replace files whose content differs, after backing up their current state
  -y, --yes                 Do not ask for confirmation before writing
  --dry-run                 Write nothing; show what would be restored
  <ID> is a backup id or any unique prefix of it.

Backups live in backups/ under $AISM_DATA_DIR (else $XDG_DATA_HOME/aism, ~/.local/share/aism).
They hold whole conversations, so only you can read them. aism never deletes them.

Language order: --lang, AISM_LANG, config file, OS locale (LC_ALL, LC_MESSAGES, LANG), English.
Config file: $AISM_CONFIG_DIR/config.json, else $XDG_CONFIG_HOME/aism/, else ~/.config/aism/.

JSON contains tool inputs and results in full; they may include secrets.
export never writes inside a source directory. Only import and restore write to the Claude Code
directory, and they never overwrite an existing file silently.
";
