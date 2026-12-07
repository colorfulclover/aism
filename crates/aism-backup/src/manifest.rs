use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const SCHEMA_VERSION: u64 = 1;

/// Why a backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Manual,
    PreForceImport,
    PreRestore,
}

impl Reason {
    /// The name used in `manifest.json` and in listings.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Manual => "manual",
            Reason::PreForceImport => "pre-force-import",
            Reason::PreRestore => "pre-restore",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    pub relative_path: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u64,
    pub backup_id: String,
    pub created_at: String,
    pub aism_version: String,
    pub reason: Reason,
    pub source: String,
    pub session_id: String,
    pub root_kind: String,
    pub files: Vec<ManifestFile>,
}

/// Parses JSON that carries a `schema_version`, refusing versions other than 1
/// before looking at anything else.
pub(crate) fn parse_versioned<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| Error::Corrupt(e.to_string()))?;
    match value.get("schema_version").and_then(|v| v.as_u64()) {
        Some(SCHEMA_VERSION) => {}
        Some(other) => return Err(Error::UnsupportedVersion(other)),
        None => return Err(Error::Corrupt("missing schema_version".into())),
    }
    serde_json::from_value(value).map_err(|e| Error::Corrupt(e.to_string()))
}

/// One record in `imports.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportEntry {
    pub imported_at: String,
    pub from_source: String,
    pub from_id: String,
    pub to_tool: String,
    pub to_id: String,
    pub files: Vec<ImportedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedFile {
    pub relative_path: String,
    pub sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ImportLog {
    pub schema_version: u64,
    pub imports: Vec<ImportEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Manifest {
        Manifest {
            schema_version: 1,
            backup_id: "20261207T031500Z-1a2b3c4d".into(),
            created_at: "2026-12-07T03:15:00.000Z".into(),
            aism_version: "0.1.0".into(),
            reason: Reason::PreForceImport,
            source: "claude".into(),
            session_id: "abc".into(),
            root_kind: "claude-projects".into(),
            files: vec![ManifestFile {
                relative_path: "p/a.jsonl".into(),
                size: 3,
                sha256: "00".into(),
                mode: None,
            }],
        }
    }

    #[test]
    fn manifest_round_trips_and_names_the_reason_in_kebab_case() {
        let json = serde_json::to_string(&sample()).unwrap();
        assert!(json.contains("\"reason\":\"pre-force-import\""));
        for r in [Reason::Manual, Reason::PreForceImport, Reason::PreRestore] {
            assert_eq!(
                serde_json::to_string(&r).unwrap(),
                format!("\"{}\"", r.as_str())
            );
        }
        assert!(!json.contains("\"mode\""), "absent modes are not written");
        assert_eq!(parse_versioned::<Manifest>(&json).unwrap(), sample());
    }

    #[test]
    fn other_versions_are_refused_before_anything_else() {
        let json = r#"{"schema_version":2,"unknown":true}"#;
        assert!(matches!(
            parse_versioned::<Manifest>(json),
            Err(Error::UnsupportedVersion(2))
        ));
        assert!(matches!(
            parse_versioned::<Manifest>("{}"),
            Err(Error::Corrupt(_))
        ));
        assert!(matches!(
            parse_versioned::<Manifest>("not json"),
            Err(Error::Corrupt(_))
        ));
    }
}
