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
        Msg::ColId => "ID".into(),
        Msg::ColUpdated => "UPDATED (UTC)".into(),
        Msg::ColMessages => "MESSAGES".into(),
        Msg::ColTitle => "TITLE".into(),
        Msg::NoSessions => "no sessions found".into(),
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
  config show                  Show the effective language and where it comes from
  config get language          Print the saved language (nothing if unset)
  config set language <ja|en>  Save the default language
  config unset language        Remove the saved language

<ID> is a session id or any unique prefix of it.

Options for every command:
  --lang <ja|en>      Language of this run
  --claude-dir <PATH> Claude Code projects directory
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

Options for export:
  --format <markdown|json>  Output format (default: markdown)
  -o, --output <FILE>       Write to FILE instead of standard output
  --force                   Overwrite an existing FILE

Language order: --lang, AISM_LANG, config file, OS locale (LC_ALL, LC_MESSAGES, LANG), English.
Config file: $AISM_CONFIG_DIR/config.json, else $XDG_CONFIG_HOME/aism/, else ~/.config/aism/.

JSON contains tool inputs and results in full; they may include secrets.
Writing inside the Claude Code directory is always refused.
";
