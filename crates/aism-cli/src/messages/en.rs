use super::Msg;

pub fn render(msg: &Msg) -> String {
    match msg {
        Msg::LabelError => "error: ".into(),
        Msg::LabelWarning => "warning: ".into(),
        Msg::UsageUnknownArg(a) => format!("unknown option or argument: {a}"),
        Msg::UsageInvalidValue { arg, value } => format!("invalid value {value:?} for {arg}"),
        Msg::UsageMissingArg(a) => format!("missing required argument: {a}"),
        Msg::UsageUnknownCommand(c) => format!("unknown command: {c}"),
        Msg::UsageMissingCommand => "a command is required".into(),
        Msg::UsageInvalidLang(v) => format!("unsupported language {v:?} (use ja or en)"),
        Msg::UsageGeneric(d) => format!("invalid usage: {d}"),
        Msg::UsageHint => "Run `aism --help` for usage.".into(),
        Msg::Warning { fallback, .. } => fallback.clone(),
        Msg::MoreWarnings(n) => format!("... and {n} more warnings (use -v to show all)"),
        Msg::ConfigBroken { path, detail } => {
            format!("ignored the config file {path}: {detail}")
        }
        Msg::ErrNotFound(id) => format!("session not found: {id}"),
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
  list    List sessions, newest first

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
";
