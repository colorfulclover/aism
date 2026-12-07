/// What kind of problem a [`Warning`] reports.
///
/// Front ends use the code and [`Warning::args`] to build a message in the
/// user's language. Unknown codes fall back to the English
/// [`Warning::message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WarningCode {
    /// A catch-all for warnings without a specific kind.
    Other,
    /// A line that is not valid JSON was skipped. Args: detail.
    InvalidJsonLine,
    /// NUL-only lines were skipped. Args: count.
    NulLines,
    /// Invalid UTF-8 was replaced while reading. Args: count.
    LossyUtf8,
    /// Broken lines beyond the warning cap were skipped. Args: count.
    MoreBrokenLines,
    /// A message could not be interpreted and was skipped. Args: detail.
    UnreadableMessage,
    /// A timestamp could not be read and was ignored. Args: value.
    InvalidTimestamp,
    /// A content block of an unknown type was skipped. Args: type name.
    UnknownBlockType,
    /// The source directory does not exist. Args: path.
    DirectoryNotFound,
    /// A directory could not be read. Args: path, detail.
    DirectoryUnreadable,
    /// One session could not be read. Args: detail.
    SessionUnreadable,
    /// A step of an unknown source or type was skipped. Args: source, type.
    UnknownStepKind,
    /// The search index was deleted and created again. Args: reason
    /// (`version`, `corrupt` or `policy`).
    IndexRebuilt,
    /// The same session id exists in several places. Args: id, path used.
    DuplicateSessionId,
    /// `CLAUDE_CONFIG_DIR` was unusable and the default was used. Args: path.
    ConfigDirFallback,
    /// A database with a write-ahead log could not be copied for reading, so
    /// the original was opened without the log and recent rows may be missing.
    /// Args: store (`cli` or `gui`).
    SnapshotFallback,
    /// Part of a session was not written when importing. Args: what
    /// (`system-message`, `thinking`, `empty-message`).
    NotImported,
    /// A message had no timestamp when importing, so a neighbour's was used.
    /// Args: message number (from 1).
    TimestampFilled,
}

/// A non-fatal problem found while reading, such as a broken line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Warning {
    /// An English description, always present.
    pub message: String,
    /// Where it happened, e.g. `"line 120"`.
    pub location: Option<String>,
    /// The kind of problem.
    pub code: WarningCode,
    /// Values to embed in a localized message; meaning depends on `code`.
    pub args: Vec<String>,
}

impl Warning {
    /// A warning without a specific kind ([`WarningCode::Other`]).
    pub fn new(message: impl Into<String>) -> Self {
        Warning {
            message: message.into(),
            location: None,
            code: WarningCode::Other,
            args: Vec::new(),
        }
    }

    /// A warning of a specific kind, with the values a front end needs to
    /// localize it and an English fallback message.
    pub fn coded(code: WarningCode, args: Vec<String>, message: impl Into<String>) -> Self {
        Warning {
            message: message.into(),
            location: None,
            code,
            args,
        }
    }

    pub fn at(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }
}

/// A value together with the warnings collected while producing it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Collected<T> {
    pub value: T,
    pub warnings: Vec<Warning>,
}

impl<T> Collected<T> {
    pub fn new(value: T) -> Self {
        Collected {
            value,
            warnings: Vec::new(),
        }
    }

    pub fn with_warnings(mut self, warnings: Vec<Warning>) -> Self {
        self.warnings = warnings;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_warnings_with_value() {
        let c = Collected::new(1).with_warnings(vec![Warning::new("bad line").at("line 3")]);
        assert_eq!(c.value, 1);
        assert_eq!(c.warnings[0].location.as_deref(), Some("line 3"));
    }

    #[test]
    fn plain_warning_has_other_code_and_no_args() {
        let w = Warning::new("x");
        assert_eq!(w.code, WarningCode::Other);
        assert!(w.args.is_empty());
    }

    #[test]
    fn coded_warning_keeps_code_args_message_and_location() {
        let w = Warning::coded(WarningCode::NulLines, vec!["3".into()], "skipped 3").at("a.jsonl");
        assert_eq!(w.code, WarningCode::NulLines);
        assert_eq!(w.args, vec!["3".to_string()]);
        assert_eq!(w.message, "skipped 3");
        assert_eq!(w.location.as_deref(), Some("a.jsonl"));
    }

    #[test]
    fn starts_without_warnings() {
        assert!(Collected::new(()).warnings.is_empty());
    }
}
