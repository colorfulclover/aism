use std::path::PathBuf;

use crate::{Collected, Result, Session, SessionId};

/// Options for [`SessionSink::render`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderOptions {
    /// The working directory to record for the imported session. Used when
    /// the session has none of its own.
    pub cwd: Option<String>,
    /// Build a fresh session id instead of the one derived from the input.
    pub new_id: bool,
}

impl RenderOptions {
    pub fn new() -> Self {
        RenderOptions::default()
    }

    pub fn with_cwd(mut self, cwd: impl Into<String>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn with_new_id(mut self, new_id: bool) -> Self {
        self.new_id = new_id;
        self
    }
}

/// One file to be created, with a path relative to the tool's storage root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFile {
    pub relative_path: PathBuf,
    pub bytes: Vec<u8>,
}

impl RenderedFile {
    pub fn new(relative_path: impl Into<PathBuf>, bytes: Vec<u8>) -> Self {
        RenderedFile {
            relative_path: relative_path.into(),
            bytes,
        }
    }
}

/// The result of rendering a session for one tool.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rendered {
    /// The id the session has in the target tool.
    pub session_id: SessionId,
    pub files: Vec<RenderedFile>,
}

impl Rendered {
    pub fn new(session_id: SessionId, files: Vec<RenderedFile>) -> Self {
        Rendered { session_id, files }
    }
}

/// Turns a session into the files of one AI tool.
///
/// Rendering does no I/O: it only decides what the files contain and where
/// they go. Writing them safely is the job of a separate component
/// (ADR-0018). Implementations must return relative paths that stay inside
/// the tool's storage root.
pub trait SessionSink {
    /// Human-readable name of the tool, e.g. `"claude"`.
    fn name(&self) -> &str;

    /// Renders `session` for the tool.
    ///
    /// Problems that do not stop the rendering are returned as warnings.
    fn render(&self, session: &Session, options: &RenderOptions) -> Result<Collected<Rendered>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, Role, SessionSummary};

    struct OneFileSink;

    impl SessionSink for OneFileSink {
        fn name(&self) -> &str {
            "one"
        }

        fn render(&self, s: &Session, o: &RenderOptions) -> Result<Collected<Rendered>> {
            let id = if o.new_id { "fresh" } else { &s.summary.id.0 };
            Ok(Collected::new(Rendered::new(
                SessionId(id.to_string()),
                vec![RenderedFile::new(format!("{id}.txt"), b"x".to_vec())],
            )))
        }
    }

    fn session() -> Session {
        Session::new(
            SessionSummary::new(SessionId("s1".into())),
            vec![Message::text(Role::User, "hi")],
        )
    }

    #[test]
    fn options_default_to_no_cwd_and_derived_id() {
        let o = RenderOptions::new();
        assert_eq!((o.cwd.as_deref(), o.new_id), (None, false));
        let o = RenderOptions::new().with_cwd("/w").with_new_id(true);
        assert_eq!((o.cwd.as_deref(), o.new_id), (Some("/w"), true));
    }

    #[test]
    fn a_sink_renders_through_the_trait() {
        let sink: &dyn SessionSink = &OneFileSink;
        let out = sink.render(&session(), &RenderOptions::new()).unwrap();
        assert_eq!(out.value.session_id, SessionId("s1".into()));
        assert_eq!(out.value.files[0].relative_path, PathBuf::from("s1.txt"));
        let fresh = sink
            .render(&session(), &RenderOptions::new().with_new_id(true))
            .unwrap();
        assert_eq!(fresh.value.session_id, SessionId("fresh".into()));
    }
}
