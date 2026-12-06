use std::io::Write;

use aism_core::SessionSource;
use aism_export::Language;

use crate::args::{ContentArgs, ExportFormat};
use crate::output::Reporter;

use super::export::{self, Request};

/// `show <id>` is `export <id> --format markdown` to standard output.
pub fn run(
    source: &dyn SessionSource,
    root: &std::path::Path,
    id: &str,
    content: &ContentArgs,
    lang: Language,
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    let req = Request {
        id,
        format: ExportFormat::Markdown,
        content,
        output: None,
        force: false,
        root,
        lang,
    };
    export::run(source, &req, out, rep)
}
