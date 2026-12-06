//! Finds transcript files under the `projects` directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use aism_core::{Warning, WarningCode};
use serde::Deserialize;

pub(crate) struct Found {
    pub files: Vec<PathBuf>,
    pub warnings: Vec<Warning>,
}

/// A session id is a file name, never a path.
pub(crate) fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && id != ".." && id != "." && !id.contains(['/', '\\', '\0'])
}

/// All `<root>/<project>/<id>.jsonl` files, in a stable order. A missing root is
/// a warning, not an error: Claude Code may simply not be used on this machine.
pub(crate) fn session_files(root: &Path) -> io::Result<Found> {
    let mut found = Found {
        files: Vec::new(),
        warnings: Vec::new(),
    };
    let projects = match fs::read_dir(root) {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            found.warnings.push(Warning::coded(
                WarningCode::DirectoryNotFound,
                vec![root.display().to_string()],
                format!("directory not found: {}", root.display()),
            ));
            return Ok(found);
        }
        Err(e) => return Err(e),
    };
    for project in projects.filter_map(Result::ok) {
        let dir = project.path();
        if !dir.is_dir() {
            continue;
        }
        match fs::read_dir(&dir) {
            Ok(entries) => found.files.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "jsonl")),
            ),
            Err(e) => found.warnings.push(Warning::coded(
                WarningCode::DirectoryUnreadable,
                vec![dir.display().to_string(), e.to_string()],
                format!("could not read {}: {e}", dir.display()),
            )),
        }
    }
    found.files.sort();
    Ok(found)
}

/// Files named `<id>.jsonl` in any project. The id must already be safe.
pub(crate) fn find_by_id(root: &Path, id: &str) -> io::Result<Vec<PathBuf>> {
    let file_name = format!("{id}.jsonl");
    let projects = match fs::read_dir(root) {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut files: Vec<PathBuf> = projects
        .filter_map(Result::ok)
        .map(|p| p.path().join(&file_name))
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    Ok(files)
}

#[derive(Deserialize)]
struct CustomTitle {
    #[serde(rename = "customTitle")]
    custom_title: Option<String>,
}

/// The name the user gave the session (`<id>/custom-title.json`), if any.
pub(crate) fn read_custom_title(session_file: &Path) -> Option<String> {
    let text =
        fs::read_to_string(session_file.with_extension("").join("custom-title.json")).ok()?;
    serde_json::from_str::<CustomTitle>(&text)
        .ok()?
        .custom_title
        .filter(|t| !t.trim().is_empty())
}
