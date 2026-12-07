//! The `aism` command line. `run` takes its arguments, environment and
//! output streams explicitly so tests can drive it without a process.

mod args;
mod commands;
mod config;
mod env;
mod messages;
mod output;
mod sources;
mod table;
mod terminal;

use aism_export::Language;
use clap::Parser;
use std::io::{self, Write};

use args::{Cli, Command};
pub use env::Env;
use messages::Msg;
use output::Reporter;
pub use terminal::Terminal;

pub const EXIT_OK: u8 = 0;
pub const EXIT_ERROR: u8 = 1;
pub const EXIT_USAGE: u8 = 2;

/// Runs `aism` with `args` (including the program name) and returns the exit code.
///
/// There is no one to ask, so commands that need a confirmation need `--yes`.
pub fn run(args: &[String], env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let mut input = io::empty();
    let mut term = Terminal {
        input: &mut input,
        interactive: false,
    };
    run_with_input(args, env, &mut term, out, err)
}

/// Like [`run`], with an input to answer questions from. `term.interactive`
/// says whether a person is typing the answers.
pub fn run_with_input(
    args: &[String],
    env: &Env,
    term: &mut Terminal<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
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

    if let Some(name) = cli.source.as_deref()
        && !sources::names().contains(&name)
    {
        rep.usage(Msg::UsageUnknownSource {
            value: name.to_string(),
            valid: sources::names().join(", "),
        });
        return EXIT_USAGE;
    }
    let dirs = sources::Dirs {
        claude: cli.claude_dir,
        antigravity: cli.antigravity_dir,
        cursor: cli.cursor_dir,
        cursor_app: cli.cursor_app_dir,
    };
    let selected = cli.source;
    match command {
        Command::Config { action } => {
            commands::config::run(&action, env, &config, (lang, lang_source), out, &mut rep)
        }
        Command::Index { rebuild, clear } => {
            let selection = sources::Selection {
                opened: Vec::new(),
                protected: sources::protected_roots(env, &dirs),
            };
            if clear {
                commands::index::run(env, &selection, rebuild, clear, &mut rep)
            } else {
                with_sources(env, &dirs, selected.as_deref(), &mut rep, |s, rep| {
                    commands::index::run(env, s, rebuild, clear, rep)
                })
            }
        }
        Command::Search {
            terms,
            limit,
            format,
            no_update,
        } => with_sources(env, &dirs, selected.as_deref(), &mut rep, |s, rep| {
            let req = commands::search::Request {
                terms: &terms,
                limit,
                format,
                no_update,
                source: selected.as_deref(),
            };
            commands::search::run(env, s, &req, out, rep)
        }),
        Command::List { format, limit } => {
            with_sources(env, &dirs, selected.as_deref(), &mut rep, |s, rep| {
                commands::list::run(&s.opened, format, limit, out, rep)
            })
        }
        Command::Show { id, content } => {
            with_sources(env, &dirs, selected.as_deref(), &mut rep, |s, rep| {
                commands::show::run(s, &id, &content, lang, out, rep)
            })
        }
        Command::Export {
            id,
            format,
            output,
            force,
            max_chars,
            content,
        } => {
            if max_chars.is_some() && format != args::ExportFormat::Handoff {
                rep.usage(Msg::UsageConflict("--max-chars / --format".into()));
                return EXIT_USAGE;
            }
            with_sources(env, &dirs, selected.as_deref(), &mut rep, |s, rep| {
                let req = commands::export::Request {
                    id: &id,
                    format,
                    content: &content,
                    output: output.as_deref(),
                    force,
                    max_chars,
                    lang,
                };
                commands::export::run(s, &req, out, rep)
            })
        }
        Command::Import {
            id,
            from_json,
            to: _,
            cwd,
            new_id,
            force,
            yes,
            dry_run,
        } => {
            let req = commands::import::Request {
                id: id.as_deref(),
                from_json: from_json.as_deref(),
                cwd: cwd.as_deref(),
                new_id,
                force,
                yes,
                dry_run,
            };
            commands::import::run(env, &dirs, selected.as_deref(), &req, term, out, &mut rep)
        }
        Command::Backup { action } => commands::backup::run(&action, env, &dirs, out, &mut rep),
        Command::Restore {
            backup,
            force,
            yes,
            dry_run,
        } => {
            let req = commands::restore::Request {
                backup: &backup,
                force,
                yes,
                dry_run,
            };
            commands::restore::run(env, &dirs, &req, term, &mut rep)
        }
    }
}

/// Opens the selected tools and runs `f` with them. Commands that do not
/// read sessions (such as `config`) never come here.
fn with_sources(
    env: &Env,
    dirs: &sources::Dirs,
    selected: Option<&str>,
    rep: &mut Reporter<'_>,
    f: impl FnOnce(&sources::Selection, &mut Reporter<'_>) -> u8,
) -> u8 {
    match sources::open(env, dirs, selected, rep) {
        Ok(selection) => f(&selection, rep),
        Err(code) => code,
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
