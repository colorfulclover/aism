//! The registry of tools aism can read (ADR-0010). Adding a tool means
//! adding an adapter crate and one entry here.

use std::path::{Path, PathBuf};

use aism_core::{Collected, Result, SessionSource, Warning};
use aism_source_antigravity::AntigravitySource;
use aism_source_claude::ClaudeCodeSource;

use crate::env::Env;
use crate::output::{Reporter, core_error};

/// Directories given on the command line.
#[derive(Debug, Default, Clone)]
pub struct Dirs {
    pub claude: Option<PathBuf>,
    pub antigravity: Option<PathBuf>,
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
    root: PathBuf,
}

struct Entry {
    name: &'static str,
    dir: fn(&Dirs) -> Option<&Path>,
    build: fn(&Env, Option<&Path>) -> Result<Collected<Built>>,
}

const ENTRIES: &[Entry] = &[
    Entry {
        name: "claude",
        dir: |d| d.claude.as_deref(),
        build: build_claude,
    },
    Entry {
        name: "antigravity",
        dir: |d| d.antigravity.as_deref(),
        build: build_antigravity,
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

fn build_claude(env: &Env, dir: Option<&Path>) -> Result<Collected<Built>> {
    if let Some(d) = dir {
        let s = ClaudeCodeSource::new(d);
        return Ok(Collected::new(Built {
            root: d.to_path_buf(),
            source: Box::new(s),
        }));
    }
    let found =
        ClaudeCodeSource::from_dirs(env.get("CLAUDE_CONFIG_DIR").map(PathBuf::from), home(env))?;
    let warnings = found.warnings;
    let s = found.value;
    Ok(Collected::new(Built {
        root: s.root().to_path_buf(),
        source: Box::new(s),
    })
    .with_warnings(warnings))
}

fn build_antigravity(env: &Env, dir: Option<&Path>) -> Result<Collected<Built>> {
    if let Some(d) = dir {
        let s = AntigravitySource::new(d);
        return Ok(Collected::new(Built {
            root: d.to_path_buf(),
            source: Box::new(s),
        }));
    }
    let s = AntigravitySource::from_dirs(home(env))?.value;
    Ok(Collected::new(Built {
        root: s.root().to_path_buf(),
        source: Box::new(s),
    }))
}

/// Data directories of all known tools, whatever is selected. Nothing is
/// opened and nothing is reported.
pub fn protected_roots(env: &Env, dirs: &Dirs) -> Vec<PathBuf> {
    ENTRIES
        .iter()
        .filter_map(|e| (e.build)(env, (e.dir)(dirs)).ok())
        .map(|found| found.value.root)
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
        let dir = (entry.dir)(dirs);
        let wanted = selected.is_none_or(|s| s == entry.name);
        let explicit = selected == Some(entry.name) || dir.is_some();
        match (entry.build)(env, dir) {
            Ok(found) => {
                protected.push(found.value.root.clone());
                if !wanted || (!explicit && !found.value.root.exists()) {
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
