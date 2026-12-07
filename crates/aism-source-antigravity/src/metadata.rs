//! `cache/conversation_metadata.json`: titles, workspaces and the subagent flag.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use aism_core::{Warning, WarningCode};
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
struct File {
    #[serde(default)]
    conversations: HashMap<String, Entry>,
}

#[derive(Debug, Default, Deserialize)]
struct Entry {
    is_internal: Option<bool>,
    summary: Option<Summary>,
}

#[derive(Debug, Default, Deserialize)]
struct Summary {
    #[serde(rename = "Title")]
    title: Option<String>,
    #[serde(rename = "WorkspaceURIs")]
    workspace_uris: Option<Vec<String>>,
}

#[derive(Debug, Default)]
pub(crate) struct Metadata(HashMap<String, Entry>);

impl Metadata {
    /// Reads the file next to the conversations. A missing file is normal; a
    /// broken one becomes a warning and the metadata is treated as empty.
    pub(crate) fn read(root: &Path, warnings: &mut Vec<Warning>) -> Metadata {
        let path = root.join("cache").join("conversation_metadata.json");
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Metadata::default(),
            Err(e) => {
                warnings.push(broken(e.to_string()));
                return Metadata::default();
            }
        };
        match serde_json::from_str::<File>(&text) {
            Ok(f) => Metadata(f.conversations),
            Err(e) => {
                warnings.push(broken(e.to_string()));
                Metadata::default()
            }
        }
    }

    pub(crate) fn is_known(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }

    /// `Some(flag)` when the metadata says whether `id` is a subagent run.
    pub(crate) fn is_internal(&self, id: &str) -> Option<bool> {
        self.0.get(id)?.is_internal
    }

    pub(crate) fn title(&self, id: &str) -> Option<String> {
        let t = self.0.get(id)?.summary.as_ref()?.title.as_deref()?.trim();
        (!t.is_empty()).then(|| t.to_string())
    }

    /// The first workspace, as a path, when it is a `file://` URL.
    pub(crate) fn workspace(&self, id: &str) -> Option<String> {
        let uri = self
            .0
            .get(id)?
            .summary
            .as_ref()?
            .workspace_uris
            .as_ref()?
            .first()?;
        file_url_to_path(uri)
    }
}

fn broken(detail: String) -> Warning {
    Warning::coded(
        WarningCode::InvalidJsonLine,
        vec![detail.clone()],
        format!("could not read the metadata file: {detail}"),
    )
    .at("cache/conversation_metadata.json")
}

/// `file:///a%20b` becomes `/a b`; `file:///C:/x` becomes `C:/x`.
fn file_url_to_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let decoded = percent_decode(rest)?;
    let bytes = decoded.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    Some(if drive {
        decoded[1..].to_string()
    } else {
        decoded
    })
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
