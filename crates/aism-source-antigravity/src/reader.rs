//! Reads a `transcript_full.jsonl` file line by line. Broken lines become warnings.

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

use aism_core::{Warning, WarningCode};

use crate::raw::RawRow;

/// At most this many broken lines are reported one by one per file.
pub(crate) const MAX_LINE_WARNINGS: usize = 20;

pub(crate) struct Row {
    /// 1-based line number in the file.
    pub line: usize,
    pub raw: RawRow,
}

pub(crate) struct Parsed {
    pub rows: Vec<Row>,
    pub warnings: Vec<Warning>,
}

/// Opens `path` read-only and parses it. `label` names the file in warnings.
pub(crate) fn read_rows(path: &Path, label: &str) -> io::Result<Parsed> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut buf = Vec::new();
    let mut rows = Vec::new();
    let mut warnings = Vec::new();
    let (mut line_no, mut nul_lines, mut lossy_lines, mut suppressed) = (0, 0usize, 0usize, 0usize);

    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        line_no += 1;
        while matches!(buf.last(), Some(b'\n' | b'\r')) {
            buf.pop();
        }
        if buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if buf.iter().all(|&b| b == 0) {
            nul_lines += 1;
            continue;
        }
        let text: Cow<str> = match std::str::from_utf8(&buf) {
            Ok(s) => Cow::Borrowed(s),
            Err(_) => {
                lossy_lines += 1;
                String::from_utf8_lossy(&buf)
            }
        };
        match serde_json::from_str::<RawRow>(&text) {
            Ok(raw) => rows.push(Row { line: line_no, raw }),
            Err(e) if warnings.len() < MAX_LINE_WARNINGS => warnings.push(
                Warning::coded(
                    WarningCode::InvalidJsonLine,
                    vec![e.to_string()],
                    format!("skipped a line that is not valid JSON: {e}"),
                )
                .at(format!("{label}:{line_no}")),
            ),
            Err(_) => suppressed += 1,
        }
    }

    if nul_lines > 0 {
        warnings.push(
            Warning::coded(
                WarningCode::NulLines,
                vec![nul_lines.to_string()],
                format!("skipped {nul_lines} NUL-only lines (likely left by an interrupted write)"),
            )
            .at(label),
        );
    }
    if lossy_lines > 0 {
        warnings.push(
            Warning::coded(
                WarningCode::LossyUtf8,
                vec![lossy_lines.to_string()],
                format!("{lossy_lines} lines contained invalid UTF-8 and were decoded lossily"),
            )
            .at(label),
        );
    }
    if suppressed > 0 {
        warnings.push(
            Warning::coded(
                WarningCode::MoreBrokenLines,
                vec![suppressed.to_string()],
                format!("{suppressed} more broken lines were skipped"),
            )
            .at(label),
        );
    }
    Ok(Parsed { rows, warnings })
}
