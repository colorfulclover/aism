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
  --format <markdown|json>  Output format (default: markdown)
  -o, --output <FILE>       Write to FILE instead of standard output
  --force                   Overwrite an existing FILE

Language order: --lang, AISM_LANG, config file, OS locale (LC_ALL, LC_MESSAGES, LANG), English.
Config file: $AISM_CONFIG_DIR/config.json, else $XDG_CONFIG_HOME/aism/, else ~/.config/aism/.

JSON contains tool inputs and results in full; they may include secrets.
Writing inside the Claude Code directory is always refused.
";
