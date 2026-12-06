//! The `aism` command line. `run` takes its arguments, environment and
//! output streams explicitly so tests can drive it without a process.

mod args;
mod commands;
mod config;
mod env;
mod messages;
mod output;
mod table;

use std::io::{self, Write};
use std::path::PathBuf;

use aism_export::Language;
use aism_source_claude::ClaudeCodeSource;
use clap::Parser;

use args::{Cli, Command};
pub use env::Env;
use messages::Msg;
use output::{Reporter, core_error};

pub const EXIT_OK: u8 = 0;
pub const EXIT_ERROR: u8 = 1;
pub const EXIT_USAGE: u8 = 2;

/// Runs `aism` with `args` (including the program name) and returns the exit code.
pub fn run(args: &[String], env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (config, config_warnings) = config::load(env);

    let parsed = Cli::try_parse_from(args);
    let flag_lang = args::scan_lang(args).and_then(Language::parse);
    let (guess, _) = config::resolve_language(flag_lang, env, &config);

    let cli = match parsed {
        Ok(cli) => cli,
        Err(e) => {
            Reporter::new(guess, false, false, err).usage(args::usage_message(&e));
            return EXIT_USAGE;
        }
    };

    let flag = match cli.lang.as_deref() {
        Some(v) => match Language::parse(v) {
            Some(l) => Some(l),
            None => {
                Reporter::new(guess, false, false, err).usage(Msg::UsageInvalidLang(v.into()));
                return EXIT_USAGE;
            }
        },
        None => None,
    };
    let (lang, lang_source) = config::resolve_language(flag, env, &config);
    let mut rep = Reporter::new(lang, cli.quiet, cli.verbose, err);

    if cli.help {
        return finish_write(out.write_all(Msg::Help.render(lang).as_bytes()), &mut rep);
    }
    if cli.version {
        let line = format!("aism {}\n", env!("CARGO_PKG_VERSION"));
        return finish_write(out.write_all(line.as_bytes()), &mut rep);
    }
    for w in config_warnings {
        rep.warn(w);
    }
    let Some(command) = cli.command else {
        rep.usage(Msg::UsageMissingCommand);
        return EXIT_USAGE;
    };

    let dir = cli.claude_dir;
    match command {
        Command::Config { action } => {
            commands::config::run(&action, env, &config, (lang, lang_source), out, &mut rep)
        }
        Command::List { format, limit } => with_source(dir, env, &mut rep, |source, rep| {
            commands::list::run(source, format, limit, out, rep)
        }),
        Command::Show { id, content } => with_source(dir, env, &mut rep, |source, rep| {
            commands::show::run(source, source.root(), &id, &content, lang, out, rep)
        }),
        Command::Export {
            id,
            format,
            output,
            force,
            content,
        } => with_source(dir, env, &mut rep, |source, rep| {
            let req = commands::export::Request {
                id: &id,
                format,
                content: &content,
                output: output.as_deref(),
                force,
                root: source.root(),
                lang,
            };
            commands::export::run(source, &req, out, rep)
        }),
    }
}

/// Opens the Claude Code source and runs `f` with it. Commands that do not
/// read sessions (such as `config`) never come here.
fn with_source(
    claude_dir: Option<PathBuf>,
    env: &Env,
    rep: &mut Reporter<'_>,
    f: impl FnOnce(&ClaudeCodeSource, &mut Reporter<'_>) -> u8,
) -> u8 {
    match open_source(claude_dir, env, rep) {
        Ok(source) => f(&source, rep),
        Err(code) => code,
    }
}

fn open_source(
    claude_dir: Option<PathBuf>,
    env: &Env,
    rep: &mut Reporter<'_>,
) -> Result<ClaudeCodeSource, u8> {
    if let Some(dir) = claude_dir {
        return Ok(ClaudeCodeSource::new(dir));
    }
    let home = env
        .get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .map(PathBuf::from);
    let config_dir = env.get("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    match ClaudeCodeSource::from_dirs(config_dir, home) {
        Ok(found) => {
            rep.warnings(&found.warnings);
            Ok(found.value)
        }
        Err(e) => {
            rep.error(core_error(&e));
            Err(EXIT_ERROR)
        }
    }
}

/// Maps the result of writing to standard output to an exit code. A closed
/// pipe is a normal way for a reader to stop, so it is not an error.
pub(crate) fn finish_write(result: io::Result<()>, rep: &mut Reporter<'_>) -> u8 {
    match result {
        Ok(()) => EXIT_OK,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => EXIT_OK,
        Err(e) => {
            rep.error(Msg::ErrIo(e.to_string()));
            EXIT_ERROR
        }
    }
}
