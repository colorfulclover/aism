use std::io::Write;

use aism_export::Language;

use crate::args::{ContentArgs, ExportFormat};
use crate::output::Reporter;
use crate::sources::Selection;

use super::export::{self, Request};

/// `show <id>` is `export <id> --format markdown` to standard output.
pub fn run(
    selection: &Selection,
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
        max_chars: None,
        lang,
    };
    export::run(selection, &req, out, rep)
}
