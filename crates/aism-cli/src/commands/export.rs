use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use aism_core::{Exporter, Session, SessionId};
use aism_export::{
    BranchSelection, ExportOptions, HandoffExporter, JsonExporter, Language, MarkdownExporter,
    ToolDetail,
};

use crate::args::{BranchesArg, ContentArgs, ExportFormat, ToolDetailArg};
use crate::messages::Msg;
use crate::output::{Reporter, core_error};
use crate::sources::{Opened, Selection};

/// Ids listed when a prefix is ambiguous.
const MAX_CANDIDATES: usize = 5;

pub struct Request<'a> {
    pub id: &'a str,
    pub format: ExportFormat,
    pub content: &'a ContentArgs,
    pub output: Option<&'a Path>,
    pub force: bool,
    pub max_chars: Option<usize>,
    pub lang: Language,
}

pub fn run(
    selection: &Selection,
    req: &Request<'_>,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    // Check the destination before reading anything.
    if let Some(path) = req.output {
        if selection.protected.iter().any(|root| is_inside(path, root)) {
            rep.error(Msg::ErrInsideSource(path.display().to_string()));
            return crate::EXIT_ERROR;
        }
        if !req.force && path.exists() {
            rep.error(Msg::ErrExists(path.display().to_string()));
            return crate::EXIT_ERROR;
        }
    }
    let session = match load(selection, req.id, rep) {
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
        ExportFormat::Handoff => {
            let exporter = HandoffExporter::new(options);
            Box::new(match req.max_chars {
                Some(n) => exporter.with_max_chars(n),
                None => exporter,
            })
        }
    }
}

/// Resolves `prefix` to one session, loads it and reports its warnings.
pub(crate) fn load(
    selection: &Selection,
    prefix: &str,
    rep: &mut Reporter<'_>,
) -> Result<Session, u8> {
    let (opened, id) = resolve(selection, prefix, rep)?;
    match opened.source.load(&id) {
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

/// Finds the one session `prefix` names. `tool:id` limits the search to one
/// tool. An exact id wins over longer ids that start with it.
pub(crate) fn resolve<'a>(
    selection: &'a Selection,
    prefix: &str,
    rep: &mut Reporter<'_>,
) -> Result<(&'a Opened, SessionId), u8> {
    let fail = |rep: &mut Reporter<'_>, msg| {
        rep.error(msg);
        Err(crate::EXIT_ERROR)
    };
    // `claude:abc` names the tool only when it is one of the selected tools.
    let (only, needle) = match prefix.split_once(':') {
        Some((tool, rest)) if selection.opened.iter().any(|o| o.name == tool) => (Some(tool), rest),
        _ => (None, prefix),
    };
    if needle.is_empty() {
        return fail(rep, Msg::ErrNotFound(prefix.to_string()));
    }
    let scope: Vec<&Opened> = selection
        .opened
        .iter()
        .filter(|o| only.is_none_or(|t| o.name == t))
        .collect();

    let mut all: Vec<(&Opened, SessionId)> = Vec::new();
    for o in &scope {
        match o.source.list() {
            Ok(l) => all.extend(l.value.into_iter().map(|s| (*o, s.id))),
            Err(e) => return fail(rep, core_error(&e)),
        }
    }
    let exact: Vec<_> = all.iter().filter(|(_, id)| id.0 == needle).collect();
    let matches: Vec<_> = if exact.is_empty() {
        all.iter()
            .filter(|(_, id)| id.0.starts_with(needle))
            .collect()
    } else {
        exact
    };
    match matches.as_slice() {
        [(o, id)] => Ok((*o, id.clone())),
        [] => {
            // Not listed (an empty session, or a subagent run): let each tool decide.
            let loadable: Vec<&&Opened> = scope
                .iter()
                .filter(|o| o.source.load(&SessionId(needle.to_string())).is_ok())
                .collect();
            match loadable.as_slice() {
                [o] => Ok((**o, SessionId(needle.to_string()))),
                [] => fail(rep, Msg::ErrNotFound(prefix.to_string())),
                many => fail(
                    rep,
                    ambiguous(
                        prefix,
                        many.iter()
                            .map(|o| format!("{}:{needle}", o.name))
                            .collect(),
                    ),
                ),
            }
        }
        many => fail(
            rep,
            ambiguous(
                prefix,
                many.iter()
                    .map(|(o, id)| format!("{}:{}", o.name, id.0))
                    .collect(),
            ),
        ),
    }
}

fn ambiguous(prefix: &str, qualified: Vec<String>) -> Msg {
    Msg::ErrAmbiguous {
        prefix: prefix.to_string(),
        more: qualified.len().saturating_sub(MAX_CANDIDATES),
        candidates: qualified.into_iter().take(MAX_CANDIDATES).collect(),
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
pub(crate) fn is_inside(path: &Path, root: &Path) -> bool {
    real_path(path).starts_with(real_path(root))
}

fn real_path(path: &Path) -> PathBuf {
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
