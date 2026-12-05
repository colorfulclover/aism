use crate::{Collected, Result, Session, SessionId, SessionSummary};

/// Read-only access to the sessions of one AI tool.
///
/// Importing is intentionally a separate concern (interface segregation).
pub trait SessionSource {
    /// Human-readable name of the tool, e.g. `"claude-code"`.
    fn name(&self) -> &str;

    /// Lists the sessions that can be found.
    ///
    /// Problems that do not stop the listing are returned as warnings.
    fn list(&self) -> Result<Collected<Vec<SessionSummary>>>;

    /// Loads one session in full.
    ///
    /// Returns [`crate::Error::NotFound`] when the session does not exist.
    fn load(&self, id: &SessionId) -> Result<Collected<Session>>;
}
