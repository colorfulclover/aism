//! The registry of tools aism can read (ADR-0010). Adding a tool means
//! adding an adapter crate and one entry here.

use std::path::PathBuf;

use aism_core::{Collected, Result, SessionSource, Warning};
use aism_source_antigravity::AntigravitySource;
use aism_source_claude::ClaudeCodeSource;
use aism_source_cursor::{CursorDirs, CursorSource, Os, default_dirs};

use crate::env::Env;
use crate::output::{Reporter, core_error};

/// Directories given on the command line.
#[derive(Debug, Default, Clone)]
pub struct Dirs {
    pub claude: Option<PathBuf>,
    pub antigravity: Option<PathBuf>,
    /// The Cursor CLI directory (`~/.cursor`).
    pub cursor: Option<PathBuf>,
    /// The Cursor application data directory (the one that holds `User/`).
    pub cursor_app: Option<PathBuf>,
}

/// A source that is open for reading.
pub struct Opened {
    pub name: &'static str,
    pub source: Box<dyn SessionSource>,
}

/// The tools a command works on, and every directory that must never be written to.
pub struct Selection {
    pub opened: Vec<Opened>,
    /// Data directories of all known tools, whether or not they are selected.
    pub protected: Vec<PathBuf>,
}

struct Built {
    source: Box<dyn SessionSource>,
    /// Every directory the tool reads, so that writes into them are refused.
    roots: Vec<PathBuf>,
    /// Whether the tool has any data here. A tool without data is left out
    /// quietly unless it was asked for.
    exists: bool,
}

struct Entry {
    name: &'static str,
    /// Whether a directory was given on the command line for this tool.
    given: fn(&Dirs) -> bool,
    build: fn(&Env, &Dirs) -> Result<Collected<Built>>,
}

const ENTRIES: &[Entry] = &[
    Entry {
        name: "claude",
        given: |d| d.claude.is_some(),
        build: build_claude,
    },
    Entry {
        name: "antigravity",
        given: |d| d.antigravity.is_some(),
        build: build_antigravity,
    },
    Entry {
        name: "cursor",
        given: |d| d.cursor.is_some() || d.cursor_app.is_some(),
        build: build_cursor,
    },
];

/// The names accepted by `--source`.
pub fn names() -> Vec<&'static str> {
    ENTRIES.iter().map(|e| e.name).collect()
}

fn home(env: &Env) -> Option<PathBuf> {
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .map(PathBuf::from)
}

fn built(source: Box<dyn SessionSource>, roots: Vec<PathBuf>, exists: bool) -> Built {
    Built {
        source,
        roots,
        exists,
    }
}

fn build_claude(env: &Env, dirs: &Dirs) -> Result<Collected<Built>> {
    if let Some(d) = dirs.claude.as_deref() {
        let s = ClaudeCodeSource::new(d);
        return Ok(Collected::new(built(
            Box::new(s),
            vec![d.to_path_buf()],
            d.exists(),
        )));
    }
    let found =
        ClaudeCodeSource::from_dirs(env.get("CLAUDE_CONFIG_DIR").map(PathBuf::from), home(env))?;
    let warnings = found.warnings;
    let s = found.value;
    let root = s.root().to_path_buf();
    let exists = root.exists();
    Ok(Collected::new(built(Box::new(s), vec![root], exists)).with_warnings(warnings))
}

fn build_antigravity(env: &Env, dirs: &Dirs) -> Result<Collected<Built>> {
    let s = match dirs.antigravity.as_deref() {
        Some(d) => AntigravitySource::new(d),
        None => AntigravitySource::from_dirs(home(env))?.value,
    };
    let root = s.root().to_path_buf();
    let exists = root.exists();
    Ok(Collected::new(built(Box::new(s), vec![root], exists)))
}

/// Cursor keeps data in two places (ADR-0015). Each can be given separately;
/// the other falls back to the default for this operating system.
fn build_cursor(env: &Env, dirs: &Dirs) -> Result<Collected<Built>> {
    let chosen = match (&dirs.cursor, &dirs.cursor_app) {
        (Some(cli), Some(app)) => CursorDirs {
            cli: cli.clone(),
            app: app.clone(),
        },
        (cli, app) => {
            let d = default_dirs(Os::current(), home(env), &|k| {
                env.get(k).map(str::to_string)
            })?;
            CursorDirs {
                cli: cli.clone().unwrap_or(d.cli),
                app: app.clone().unwrap_or(d.app),
            }
        }
    };
    let s = CursorSource::new(chosen);
    let exists = s.cli_dir().join("chats").is_dir()
        || s.app_dir()
            .join("User")
            .join("globalStorage")
            .join("state.vscdb")
            .is_file();
    let roots = vec![s.cli_dir().to_path_buf(), s.app_dir().to_path_buf()];
    Ok(Collected::new(built(Box::new(s), roots, exists)))
}

/// The Claude Code `projects` directory, where `import` and `restore` write.
/// Nothing is opened. Warnings (such as a fallback from `CLAUDE_CONFIG_DIR`)
/// are returned with it.
pub fn claude_root(env: &Env, dirs: &Dirs) -> Result<Collected<PathBuf>> {
    let found = build_claude(env, dirs)?;
    let root = found.value.roots.first().cloned().unwrap_or_default();
    Ok(Collected::new(root).with_warnings(found.warnings))
}

/// Data directories of all known tools, whatever is selected. Nothing is
/// opened and nothing is reported.
pub fn protected_roots(env: &Env, dirs: &Dirs) -> Vec<PathBuf> {
    ENTRIES
        .iter()
        .filter_map(|e| (e.build)(env, dirs).ok())
        .flat_map(|found| found.value.roots)
        .collect()
}

/// Opens the selected tools (all of them when `selected` is `None`).
///
/// A tool is skipped quietly when its directory is missing, unless the user
/// asked for it with `--source` or gave its directory. When no tool can be
/// opened because a directory cannot be decided, the error is returned.
pub fn open(
    env: &Env,
    dirs: &Dirs,
    selected: Option<&str>,
    rep: &mut Reporter<'_>,
) -> std::result::Result<Selection, u8> {
    let mut opened = Vec::new();
    let mut protected = Vec::new();
    let mut first_error = None;
    for entry in ENTRIES {
        let wanted = selected.is_none_or(|s| s == entry.name);
        let explicit = selected == Some(entry.name) || (entry.given)(dirs);
        match (entry.build)(env, dirs) {
            Ok(found) => {
                protected.extend(found.value.roots.iter().cloned());
                if !wanted || (!explicit && !found.value.exists) {
                    continue;
                }
                let warnings: Vec<Warning> = found.warnings;
                rep.warnings(&warnings);
                opened.push(Opened {
                    name: entry.name,
                    source: found.value.source,
                });
            }
            Err(e) if wanted => {
                if explicit {
                    rep.error(core_error(&e));
                    return Err(crate::EXIT_ERROR);
                }
                first_error.get_or_insert(e);
            }
            Err(_) => {}
        }
    }
    if opened.is_empty()
        && let Some(e) = first_error
    {
        rep.error(core_error(&e));
        return Err(crate::EXIT_ERROR);
    }
    Ok(Selection { opened, protected })
}
