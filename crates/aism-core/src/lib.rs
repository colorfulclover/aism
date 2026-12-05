//! Core domain model and traits for aism (AI Session Manager).
//!
//! This crate knows nothing about concrete tools (Claude, Cursor, ...).
//! Tool adapters implement [`SessionSource`]; output formats implement [`Exporter`].

mod error;
mod export;
mod model;
mod source;

pub use error::{Error, Result};
pub use export::Exporter;
pub use model::{Message, Role, Session, SessionId, SessionSummary};
pub use source::SessionSource;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct FakeSource;

    impl SessionSource for FakeSource {
        fn name(&self) -> &str {
            "fake"
        }

        fn list(&self) -> Result<Vec<SessionSummary>> {
            Ok(vec![summary("1")])
        }

        fn load(&self, id: &SessionId) -> Result<Session> {
            if id.0 == "1" {
                Ok(Session {
                    summary: summary("1"),
                    messages: vec![Message {
                        role: Role::User,
                        content: "hi".into(),
                    }],
                })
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
            for m in &session.messages {
                writeln!(out, "{}", m.content)?;
            }
            Ok(())
        }
    }

    fn summary(id: &str) -> SessionSummary {
        SessionSummary {
            id: SessionId(id.into()),
            title: None,
            updated_at: None,
        }
    }

    #[test]
    fn source_and_exporter_compose_through_traits() {
        let source: &dyn SessionSource = &FakeSource;
        let exporter: &dyn Exporter = &PlainExporter;
        let id = &source.list().unwrap()[0].id;
        let mut buf = Vec::new();
        exporter
            .export(&source.load(id).unwrap(), &mut buf)
            .unwrap();
        assert_eq!(String::from_utf8(buf).unwrap(), "hi\n");
    }

    #[test]
    fn missing_session_is_not_found() {
        let err = FakeSource.load(&SessionId("x".into())).unwrap_err();
        assert!(matches!(err, Error::NotFound(_)));
    }
}
