//! Argument parsing with clap. Help and version flags are handled by `run`
//! so that all text can be localized.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "aism",
    disable_help_flag = true,
    disable_help_subcommand = true,
    disable_version_flag = true
)]
pub struct Cli {
    /// Language of this run (`ja` or `en`).
    #[arg(long, global = true, value_name = "LANG")]
    pub lang: Option<String>,
    /// Only this tool (`claude`, `antigravity` or `cursor`).
    #[arg(long, global = true, value_name = "NAME")]
    pub source: Option<String>,
    /// The Antigravity CLI data directory.
    #[arg(long = "antigravity-dir", global = true, value_name = "PATH")]
    pub antigravity_dir: Option<PathBuf>,
    /// The Cursor CLI directory (`~/.cursor`).
    #[arg(long = "cursor-dir", global = true, value_name = "PATH")]
    pub cursor_dir: Option<PathBuf>,
    /// The Cursor application data directory (the one that holds `User/`).
    #[arg(long = "cursor-app-dir", global = true, value_name = "PATH")]
    pub cursor_app_dir: Option<PathBuf>,
    /// The Claude Code `projects` directory.
    #[arg(long = "claude-dir", global = true, value_name = "PATH")]
    pub claude_dir: Option<PathBuf>,
    #[arg(short, long, global = true)]
    pub quiet: bool,
    #[arg(short, long, global = true)]
    pub verbose: bool,
    #[arg(short = 'h', long, global = true)]
    pub help: bool,
    #[arg(short = 'V', long, global = true)]
    pub version: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List sessions.
    List {
        #[arg(long, value_enum, default_value_t = ListFormat::Table)]
        format: ListFormat,
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },
    /// Print a session as Markdown.
    Show {
        /// Session id or a unique prefix of it.
        id: String,
        #[command(flatten)]
        content: ContentArgs,
    },
    /// Update the search index, rebuild it, or delete it.
    Index {
        /// Delete the index and build it again.
        #[arg(long, conflicts_with = "clear")]
        rebuild: bool,
        /// Delete the index file.
        #[arg(long)]
        clear: bool,
    },
    /// Search the text of all sessions.
    Search {
        /// Words that must all appear in one message.
        #[arg(required = true, num_args = 1..)]
        terms: Vec<String>,
        #[arg(long, value_name = "N", default_value_t = 20)]
        limit: usize,
        #[arg(long, value_enum, default_value_t = ListFormat::Table)]
        format: ListFormat,
        /// Search the index as it is, without updating it first.
        #[arg(long = "no-update")]
        no_update: bool,
    },
    /// Show or change the saved settings.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Export a session.
    Export {
        /// Session id or a unique prefix of it.
        id: String,
        #[arg(long, value_enum, default_value_t = ExportFormat::Markdown)]
        format: ExportFormat,
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
        #[arg(long)]
        force: bool,
        /// Length limit for `--format handoff`.
        #[arg(long = "max-chars", value_name = "N")]
        max_chars: Option<usize>,
        #[command(flatten)]
        content: ContentArgs,
    },
    /// Import a session into Claude Code.
    Import {
        /// Session id or a unique prefix of it.
        #[arg(required_unless_present = "from_json", conflicts_with = "from_json")]
        id: Option<String>,
        /// Import from aism JSON instead of a session id.
        #[arg(long = "from-json", value_name = "FILE")]
        from_json: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = ImportTarget::Claude)]
        to: ImportTarget,
        /// Working directory of the imported session.
        #[arg(long, value_name = "PATH")]
        cwd: Option<String>,
        #[arg(long = "new-id")]
        new_id: bool,
        #[arg(long)]
        force: bool,
        #[arg(short = 'y', long)]
        yes: bool,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Copy, list and check backups of Claude Code sessions.
    Backup {
        #[command(subcommand)]
        action: BackupAction,
    },
    /// Put a backup back where it came from.
    Restore {
        /// Backup id or a unique prefix of it.
        backup: String,
        #[arg(long)]
        force: bool,
        #[arg(short = 'y', long)]
        yes: bool,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum BackupAction {
    /// Copy the raw files of a session.
    Create {
        /// Session id or a unique prefix of it.
        id: String,
    },
    /// List backups, newest first.
    List {
        #[arg(long, value_enum, default_value_t = ListFormat::Table)]
        format: ListFormat,
    },
    /// Check the copies against the manifest.
    Verify {
        /// Backup id or a unique prefix of it.
        id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ImportTarget {
    Claude,
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Show the effective language and where it comes from.
    Show,
    /// Print a saved value (nothing if unset).
    Get { key: ConfigKey },
    /// Save a value.
    Set { key: ConfigKey, value: String },
    /// Remove a saved value.
    Unset { key: ConfigKey },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ConfigKey {
    Language,
}

/// Which parts of the conversation to write.
#[derive(Debug, clap::Args)]
pub struct ContentArgs {
    #[arg(long, value_enum)]
    pub branches: Option<BranchesArg>,
    #[arg(long, conflicts_with = "no_thinking")]
    pub thinking: bool,
    #[arg(long = "no-thinking")]
    pub no_thinking: bool,
    #[arg(long = "tool-detail", value_enum)]
    pub tool_detail: Option<ToolDetailArg>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ExportFormat {
    Markdown,
    Json,
    Handoff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BranchesArg {
    Active,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ToolDetailArg {
    Omit,
    Summary,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ListFormat {
    Table,
    Json,
}

/// Turns a clap error into a localizable message.
pub fn usage_message(err: &clap::Error) -> crate::messages::Msg {
    use clap::error::{ContextKind, ContextValue, ErrorKind};

    use crate::messages::Msg;

    let ctx = |kind| match err.get(kind) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        Some(ContextValue::Strings(v)) => Some(v.join(", ")),
        _ => None,
    };
    match err.kind() {
        ErrorKind::UnknownArgument => ctx(ContextKind::InvalidArg).map(Msg::UsageUnknownArg),
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => ctx(ContextKind::InvalidArg)
            .zip(ctx(ContextKind::InvalidValue))
            .map(|(arg, value)| Msg::UsageInvalidValue { arg, value }),
        ErrorKind::MissingRequiredArgument => {
            ctx(ContextKind::InvalidArg).map(Msg::UsageMissingArg)
        }
        ErrorKind::InvalidSubcommand => {
            ctx(ContextKind::InvalidSubcommand).map(Msg::UsageUnknownCommand)
        }
        ErrorKind::ArgumentConflict => ctx(ContextKind::InvalidArg)
            .zip(ctx(ContextKind::PriorArg))
            .map(|(a, b)| Msg::UsageConflict(format!("{a} / {b}"))),
        ErrorKind::MissingSubcommand => Some(Msg::UsageMissingCommand),
        _ => None,
    }
    .unwrap_or_else(|| {
        let first = err.to_string();
        let first = first
            .lines()
            .next()
            .unwrap_or("")
            .trim_start_matches("error: ");
        Msg::UsageGeneric(first.to_string())
    })
}

/// The value of `--lang` found by scanning, for localizing parse errors.
pub fn scan_lang(args: &[String]) -> Option<&str> {
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--" {
            return None;
        }
        if a == "--lang" {
            return it.next().map(String::as_str);
        }
        if let Some(v) = a.strip_prefix("--lang=") {
            return Some(v);
        }
    }
    None
}
