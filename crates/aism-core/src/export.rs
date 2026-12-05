use std::io::Write;

use crate::{Result, Session};

/// Writes a session in one output format.
pub trait Exporter {
    /// Format name, e.g. `"markdown"` or `"json"`.
    fn format_name(&self) -> &str;

    /// Writes `session` to `out`.
    fn export(&self, session: &Session, out: &mut dyn Write) -> Result<()>;
}
