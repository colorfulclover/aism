//! Claude Code session source for aism.
//!
//! Reads `~/.claude/projects/*/<id>.jsonl` and exposes it as an
//! [`aism_core::SessionSource`]. Files are only ever opened for reading.
//! [`ClaudeSink`] renders a session in the same format (without writing it).

mod assemble;
mod branch;
mod discovery;
mod raw;
mod reader;
mod render;
mod summary;

use std::cmp::Reverse;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use aism_core::{
    Collected, Error, Result, Session, SessionId, SessionSource, SessionSummary, Warning,
    WarningCode,
};

pub use render::ClaudeSink;

/// Reads Claude Code sessions from a `projects` directory.
#[derive(Debug, Clone)]
pub struct ClaudeCodeSource {
    root: PathBuf,
}

impl ClaudeCodeSource {
    /// Uses `root` as the `projects` directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        ClaudeCodeSource { root: root.into() }
    }

    /// The `projects` directory this source reads.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Finds the directory from `CLAUDE_CONFIG_DIR`, or else from the home directory.
    pub fn from_env() -> Result<Collected<Self>> {
        let non_empty = |name: &str| std::env::var_os(name).filter(|v: &OsString| !v.is_empty());
        let home = non_empty("HOME").or_else(|| non_empty("USERPROFILE"));
        Self::from_dirs(
            non_empty("CLAUDE_CONFIG_DIR").map(PathBuf::from),
            home.map(PathBuf::from),
        )
    }

    /// Like [`from_env`](Self::from_env), with the values given explicitly.
    ///
    /// A `config_dir` without a `projects` directory falls back to
    /// `<home>/.claude/projects` and returns a warning.
    pub fn from_dirs(
        config_dir: Option<PathBuf>,
        home: Option<PathBuf>,
    ) -> Result<Collected<Self>> {
        let mut warnings = Vec::new();
        if let Some(config) = config_dir {
            let projects = config.join("projects");
            if projects.is_dir() {
                return Ok(Collected::new(Self::new(projects)));
            }
            warnings.push(Warning::coded(
                WarningCode::ConfigDirFallback,
                vec![projects.display().to_string()],
                format!(
                    "CLAUDE_CONFIG_DIR is set but {} does not exist; using the default location",
                    projects.display()
                ),
            ));
        }
        let home = home.ok_or_else(|| {
            Error::Io(io::Error::new(
                io::ErrorKind::NotFound,
                "home directory is unknown",
            ))
        })?;
        let source = Self::new(home.join(".claude").join("projects"));
        Ok(Collected::new(source).with_warnings(warnings))
    }
}

impl ClaudeCodeSource {
    /// Every file that belongs to a session, as paths relative to the `projects`
    /// directory: the transcript, and everything in the directory named after
    /// the session (the custom title, sub-agent records). If the same id exists
    /// in several projects, all of them are included. Symbolic links are not
    /// followed.
    ///
    /// Returns [`Error::NotFound`] when there is no transcript with that id.
    pub fn session_files(&self, id: &SessionId) -> Result<Vec<PathBuf>> {
        if !discovery::is_safe_id(&id.0) {
            return Err(Error::NotFound(id.0.clone()));
        }
        let mains = discovery::find_by_id(&self.root, &id.0)?;
        if mains.is_empty() {
            return Err(Error::NotFound(id.0.clone()));
        }
        let mut files = Vec::new();
        for main in mains {
            let companion = main.with_extension("");
            files.push(main);
            if companion.is_dir() {
                collect_files(&companion, &mut files)?;
            }
        }
        let mut relative: Vec<PathBuf> = files
            .iter()
            .filter_map(|f| f.strip_prefix(&self.root).ok().map(Path::to_path_buf))
            .collect();
        relative.sort();
        Ok(relative)
    }
}

/// All regular files under `dir`, without following symbolic links.
fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_files(&entry.path(), out)?;
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}

impl SessionSource for ClaudeCodeSource {
    fn name(&self) -> &str {
        "claude-code"
    }

    fn list(&self) -> Result<Collected<Vec<SessionSummary>>> {
        let found = discovery::session_files(&self.root)?;
        let mut warnings = found.warnings;
        let mut summaries = Vec::new();
        for path in found.files {
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            match read_session(&path, id) {
                Ok(c) => {
                    warnings.extend(c.warnings);
                    if !c.value.messages.is_empty() {
                        summaries.push(c.value.summary);
                    }
                }
                Err(e) => warnings.push(
                    Warning::coded(
                        WarningCode::SessionUnreadable,
                        vec![e.to_string()],
                        format!("could not read the session: {e}"),
                    )
                    .at(file_label(&path)),
                ),
            }
        }
        summaries.sort_by(|a, b| {
            (Reverse(a.updated_at), &a.id.0).cmp(&(Reverse(b.updated_at), &b.id.0))
        });
        Ok(Collected::new(summaries).with_warnings(warnings))
    }

    fn load(&self, id: &SessionId) -> Result<Collected<Session>> {
        if !discovery::is_safe_id(&id.0) {
            return Err(Error::NotFound(id.0.clone()));
        }
        let mut files = discovery::find_by_id(&self.root, &id.0)?;
        if files.is_empty() {
            return Err(Error::NotFound(id.0.clone()));
        }
        let mut warnings = Vec::new();
        if files.len() > 1 {
            files.sort_by_key(|p| Reverse(modified(p)));
            warnings.push(Warning::coded(
                WarningCode::DuplicateSessionId,
                vec![id.0.clone(), files[0].display().to_string()],
                format!(
                    "session {} exists in more than one place; using the most recently modified: {}",
                    id.0,
                    files[0].display()
                ),
            ));
        }
        let mut loaded = read_session(&files[0], &id.0)?;
        warnings.append(&mut loaded.warnings);
        Ok(loaded.with_warnings(warnings))
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Reads one transcript file into a session. List and load share this path.
fn read_session(path: &Path, id: &str) -> Result<Collected<Session>> {
    let label = file_label(path);
    let mut parsed = reader::read_rows(path, &label)?;
    let off_branch = branch::off_branch_rows(&parsed.rows);
    let asm = assemble::assemble(&parsed.rows, &off_branch, &label, &mut parsed.warnings);
    let title = discovery::read_custom_title(path)
        .or_else(|| asm.ai_title.clone())
        .or_else(|| summary::first_prompt_title(&asm.messages));
    let summary = summary::summarize(SessionId(id.to_string()), &asm, title, modified(path));
    Ok(Collected::new(Session::new(summary, asm.messages)).with_warnings(parsed.warnings))
}
