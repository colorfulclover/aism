use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use aism_core::{Exporter, Session, SessionId, SessionSource};
use aism_export::{
    BranchSelection, ExportOptions, JsonExporter, Language, MarkdownExporter, ToolDetail,
};

use crate::args::{BranchesArg, ContentArgs, ExportFormat, ToolDetailArg};
use crate::messages::Msg;
use crate::output::{Reporter, core_error};

/// Ids listed when a prefix is ambiguous.
const MAX_CANDIDATES: usize = 5;

pub struct Request<'a> {
    pub id: &'a str,
    pub format: ExportFormat,
    pub content: &'a ContentArgs,
    pub output: Option<&'a Path>,
    pub force: bool,
    /// The directory sessions are read from; nothing is ever written inside it.
    pub root: &'a Path,
    pub lang: Language,
}

pub fn run(
    source: &dyn SessionSource,
    req: &Request<'_>,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    // Check the destination before reading anything.
    if let Some(path) = req.output {
        if is_inside(path, req.root) {
            rep.error(Msg::ErrInsideSource(path.display().to_string()));
            return crate::EXIT_ERROR;
        }
        if !req.force && path.exists() {
            rep.error(Msg::ErrExists(path.display().to_string()));
            return crate::EXIT_ERROR;
        }
    }
    let session = match load(source, req.id, rep) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let mut buf = Vec::new();
    if let Err(e) = exporter(req).export(&session, &mut buf) {
        rep.error(core_error(&e));
        return crate::EXIT_ERROR;
    }
    match req.output {
        None => crate::finish_write(out.write_all(&buf), rep),
        Some(path) => match write_file(path, &buf, req.force) {
            Ok(()) => {
                rep.info(Msg::Exported(path.display().to_string()));
                crate::EXIT_OK
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                rep.error(Msg::ErrExists(path.display().to_string()));
                crate::EXIT_ERROR
            }
            Err(e) => {
                rep.error(Msg::ErrIo(format!("{}: {e}", path.display())));
                crate::EXIT_ERROR
            }
        },
    }
}

fn exporter(req: &Request<'_>) -> Box<dyn Exporter> {
    let mut options = ExportOptions::default().with_language(req.lang);
    if let Some(b) = req.content.branches {
        options = options.with_branches(match b {
            BranchesArg::Active => BranchSelection::Active,
            BranchesArg::All => BranchSelection::All,
        });
    }
    if req.content.thinking {
        options = options.with_include_thinking(true);
    }
    if req.content.no_thinking {
        options = options.with_include_thinking(false);
    }
    if let Some(d) = req.content.tool_detail {
        options = options.with_tool_detail(match d {
            ToolDetailArg::Omit => ToolDetail::Omit,
            ToolDetailArg::Summary => ToolDetail::Summary,
            ToolDetailArg::Full => ToolDetail::Full,
        });
    }
    match req.format {
        ExportFormat::Markdown => Box::new(MarkdownExporter::new(options)),
        ExportFormat::Json => Box::new(JsonExporter::new(options)),
    }
}

/// Resolves `prefix` to one session, loads it and reports its warnings.
fn load(source: &dyn SessionSource, prefix: &str, rep: &mut Reporter<'_>) -> Result<Session, u8> {
    let id = resolve_id(source, prefix, rep)?;
    match source.load(&id) {
        Ok(c) => {
            rep.warnings(&c.warnings);
            Ok(c.value)
        }
        Err(e) => {
            rep.error(core_error(&e));
            Err(crate::EXIT_ERROR)
        }
    }
}

fn resolve_id(
    source: &dyn SessionSource,
    prefix: &str,
    rep: &mut Reporter<'_>,
) -> Result<SessionId, u8> {
    let fail = |rep: &mut Reporter<'_>, msg| {
        rep.error(msg);
        Err(crate::EXIT_ERROR)
    };
    if prefix.is_empty() {
        return fail(rep, Msg::ErrNotFound(String::new()));
    }
    let listed = match source.list() {
        Ok(l) => l,
        Err(e) => return fail(rep, core_error(&e)),
    };
    let ids: Vec<&SessionId> = listed.value.iter().map(|s| &s.id).collect();
    if let Some(exact) = ids.iter().find(|i| i.0 == prefix) {
        return Ok((*exact).clone());
    }
    let matches: Vec<&SessionId> = ids
        .into_iter()
        .filter(|i| i.0.starts_with(prefix))
        .collect();
    match matches.as_slice() {
        // Not listed (for example an empty session): let the source decide.
        [] => Ok(SessionId(prefix.to_string())),
        [one] => Ok((*one).clone()),
        many => fail(
            rep,
            Msg::ErrAmbiguous {
                prefix: prefix.to_string(),
                candidates: many
                    .iter()
                    .take(MAX_CANDIDATES)
                    .map(|i| i.0.clone())
                    .collect(),
                more: many.len().saturating_sub(MAX_CANDIDATES),
            },
        ),
    }
}

fn write_file(path: &Path, bytes: &[u8], force: bool) -> io::Result<()> {
    if force {
        return fs::write(path, bytes);
    }
    // `create_new` fails if the file appeared since the earlier check.
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)
}

/// Whether `path` would end up inside `root`, following symlinks of the
/// longest part that exists.
fn is_inside(path: &Path, root: &Path) -> bool {
    resolve(path).starts_with(resolve(root))
}

fn resolve(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut rest = Vec::new();
    let mut cur = abs.as_path();
    loop {
        if let Ok(real) = cur.canonicalize() {
            return rest.iter().rev().fold(real, |acc, p| acc.join(p));
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                cur = parent;
            }
            _ => return abs,
        }
    }
}
