//! Core domain model and traits for aism (AI Session Manager).
//!
//! This crate knows nothing about concrete tools (Claude, Cursor, ...).
//! Tool adapters implement [`SessionSource`] and [`SessionSink`]; output formats
//! implement [`Exporter`].

mod collected;
mod error;
mod export;
mod model;
mod sink;
mod source;
mod time;

pub use collected::{Collected, Warning, WarningCode};
pub use error::{Error, Result};
pub use export::Exporter;
pub use model::{Block, Branch, Message, Role, Session, SessionId, SessionSummary};
pub use sink::{RenderOptions, Rendered, RenderedFile, SessionSink};
pub use source::SessionSource;
pub use time::Timestamp;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct FakeSource;

    impl SessionSource for FakeSource {
        fn name(&self) -> &str {
            "fake"
        }

        fn list(&self) -> Result<Collected<Vec<SessionSummary>>> {
            Ok(Collected::new(vec![summary("1")])
                .with_warnings(vec![Warning::new("skipped a file")]))
        }

        fn load(&self, id: &SessionId) -> Result<Collected<Session>> {
            if id.0 == "1" {
                let blocks = vec![
                    Block::Text("hi".into()),
                    Block::ToolUse {
                        id: "t1".into(),
                        name: "ls".into(),
                        input: "{}".into(),
                    },
                ];
                Ok(Collected::new(Session::new(
                    summary("1"),
                    vec![Message::new(Role::User, blocks)],
                )))
            } else {
                Err(Error::NotFound(id.0.clone()))
            }
        }
    }

    struct PlainExporter;

    impl Exporter for PlainExporter {
        fn format_name(&self) -> &str {
            "plain"
        }

        fn export(&self, session: &Session, out: &mut dyn Write) -> Result<()> {
            for block in session.messages.iter().flat_map(|m| &m.blocks) {
                if let Block::Text(t) = block {
                    writeln!(out, "{t}")?;
                }
            }
            Ok(())
        }
    }

    fn summary(id: &str) -> SessionSummary {
        SessionSummary::new(SessionId(id.into()))
    }

    #[test]
    fn source_and_exporter_compose_through_traits() {
        let source: &dyn SessionSource = &FakeSource;
        let exporter: &dyn Exporter = &PlainExporter;
        let listing = source.list().unwrap();
        assert_eq!(listing.warnings.len(), 1);
        let session = source.load(&listing.value[0].id).unwrap();
        let mut buf = Vec::new();
        exporter.export(&session.value, &mut buf).unwrap();
        assert_eq!(String::from_utf8(buf).unwrap(), "hi\n");
    }

    #[test]
    fn missing_session_is_not_found() {
        let err = FakeSource.load(&SessionId("x".into())).unwrap_err();
        assert!(matches!(err, Error::NotFound(_)));
    }
}
