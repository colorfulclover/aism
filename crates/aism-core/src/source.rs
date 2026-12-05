use crate::{Result, Session, SessionId, SessionSummary};

/// Read-only access to the sessions of one AI tool.
///
/// Importing is intentionally a separate concern (interface segregation).
pub trait SessionSource {
    /// Human-readable name of the tool, e.g. `"claude-code"`.
    fn name(&self) -> &str;

    /// Lists the sessions that can be found.
    fn list(&self) -> Result<Vec<SessionSummary>>;

    /// Loads one session in full.
    fn load(&self, id: &SessionId) -> Result<Session>;
}
