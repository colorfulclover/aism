//! Finds conversations under the Antigravity CLI directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use aism_core::{Warning, WarningCode};

pub(crate) struct Found {
    pub ids: Vec<String>,
    pub warnings: Vec<Warning>,
}

/// A conversation id names a directory, never a path.
pub(crate) fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub(crate) fn transcript_path(root: &Path, id: &str) -> PathBuf {
    root.join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl")
}

/// Ids of the conversations that have a transcript, in a stable order. A
/// missing root is a warning, not an error: the tool may not be used here.
pub(crate) fn conversation_ids(root: &Path) -> io::Result<Found> {
    let mut found = Found {
        ids: Vec::new(),
        warnings: Vec::new(),
    };
    if !root.exists() {
        found.warnings.push(Warning::coded(
            WarningCode::DirectoryNotFound,
            vec![root.display().to_string()],
            format!("directory not found: {}", root.display()),
        ));
        return Ok(found);
    }
    let brain = root.join("brain");
    let entries = match fs::read_dir(&brain) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(found),
        Err(e) => return Err(e),
    };
    for entry in entries.filter_map(Result::ok) {
        let Some(id) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if is_safe_id(&id) && transcript_path(root, &id).is_file() {
            found.ids.push(id);
        }
    }
    found.ids.sort();
    Ok(found)
}
