//! One place Cursor keeps conversations. `CursorSource` combines them, so a
//! new place (for example the newer GUI format) is a new `Backend`.

use aism_core::{Collected, Result, Session, SessionSummary, Warning, WarningCode};

use crate::snapshot::Snapshots;

pub(crate) trait Backend {
    /// Whether the place exists on this machine at all.
    fn present(&self) -> bool;

    fn list(&self, snaps: &Snapshots) -> Result<Collected<Vec<SessionSummary>>>;

    /// `Ok(None)` when this place has no such session.
    fn load(&self, snaps: &Snapshots, id: &str) -> Result<Option<Collected<Session>>>;
}

pub(crate) fn unreadable(id: &str, reason: &str) -> Warning {
    Warning::coded(
        WarningCode::SessionUnreadable,
        vec![reason.to_string()],
        format!("could not read the session: {reason}"),
    )
    .at(id.to_string())
}

/// A single stored value as bytes, whatever SQLite type it was saved as.
pub(crate) fn value_bytes(v: rusqlite::types::Value) -> Option<Vec<u8>> {
    match v {
        rusqlite::types::Value::Blob(b) => Some(b),
        rusqlite::types::Value::Text(t) => Some(t.into_bytes()),
        _ => None,
    }
}
