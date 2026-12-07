//! Every user-facing string, as a [`Msg`] rendered per language.
//!
//! Adding a variant to [`Msg`] breaks the build until every language file
//! handles it, so no language can fall behind.

mod en;
mod ja;

use aism_core::WarningCode;

use crate::config::LangSource;
use aism_export::Language;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    // labels
    LabelError,
    LabelWarning,
    // usage errors
    UsageUnknownArg(String),
    UsageInvalidValue {
        arg: String,
        value: String,
    },
    UsageMissingArg(String),
    UsageUnknownCommand(String),
    UsageMissingCommand,
    UsageConflict(String),
    UsageInvalidLang(String),
    UsageUnknownSource {
        value: String,
        valid: String,
    },
    UsageGeneric(String),
    UsageHint,
    // warnings
    Warning {
        code: WarningCode,
        args: Vec<String>,
        fallback: String,
    },
    MoreWarnings(usize),
    ConfigBroken {
        path: String,
        detail: String,
    },
    // runtime errors
    ErrNotFound(String),
    ErrAmbiguous {
        prefix: String,
        candidates: Vec<String>,
        more: usize,
    },
    ErrConfigBroken {
        path: String,
        detail: String,
    },
    ErrNoConfigDir,
    ErrExists(String),
    ErrInsideSource(String),
    ErrIo(String),
    ErrParse(String),
    // list
    ColSource,
    ColId,
    ColUpdated,
    ColMessages,
    ColTitle,
    NoSessions,
    ColTime,
    ColRole,
    ColSnippet,
    RoleUser,
    RoleAssistant,
    NoHits,
    // index
    IndexEmptyHint,
    IndexProgress {
        tool: String,
        done: usize,
        total: usize,
    },
    IndexSynced {
        tool: String,
        added: usize,
        updated: usize,
        removed: usize,
        unchanged: usize,
        skipped: usize,
    },
    IndexCleared(String),
    ErrNoDataDir,
    ErrIndexInsideSource(String),
    // config
    ConfigLanguage {
        code: String,
        source: LangSource,
    },
    ConfigFile(Option<String>),
    ConfigSaved {
        key: String,
        value: String,
        path: String,
    },
    ConfigRemoved {
        key: String,
    },
    // export
    Exported(String),
    // help
    Help,
}

impl Msg {
    pub fn render(&self, lang: Language) -> String {
        match lang {
            Language::Ja => ja::render(self),
            _ => en::render(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<Msg> {
        let s = |x: &str| x.to_string();
        vec![
            Msg::LabelError,
            Msg::LabelWarning,
            Msg::UsageUnknownArg(s("--x")),
            Msg::UsageInvalidValue {
                arg: s("--format"),
                value: s("zzz"),
            },
            Msg::UsageMissingArg(s("<ID>")),
            Msg::UsageUnknownCommand(s("foo")),
            Msg::UsageMissingCommand,
            Msg::UsageConflict(s("--a / --b")),
            Msg::UsageInvalidLang(s("xx")),
            Msg::UsageUnknownSource {
                value: s("zzz"),
                valid: s("claude, antigravity, cursor"),
            },
            Msg::UsageGeneric(s("detail")),
            Msg::UsageHint,
            Msg::Warning {
                code: WarningCode::Other,
                args: vec![],
                fallback: s("fallback text"),
            },
            Msg::MoreWarnings(3),
            Msg::ConfigBroken {
                path: s("/p"),
                detail: s("d"),
            },
            Msg::ErrNotFound(s("abc")),
            Msg::ErrAmbiguous {
                prefix: s("ab"),
                candidates: vec![s("abc"), s("abd")],
                more: 2,
            },
            Msg::ErrConfigBroken {
                path: s("/c"),
                detail: s("d"),
            },
            Msg::ErrNoConfigDir,
            Msg::ConfigLanguage {
                code: s("ja"),
                source: LangSource::Flag,
            },
            Msg::ConfigLanguage {
                code: s("ja"),
                source: LangSource::EnvVar,
            },
            Msg::ConfigLanguage {
                code: s("ja"),
                source: LangSource::ConfigFile,
            },
            Msg::ConfigLanguage {
                code: s("ja"),
                source: LangSource::Locale,
            },
            Msg::ConfigLanguage {
                code: s("ja"),
                source: LangSource::Default,
            },
            Msg::ConfigFile(Some(s("/c.json"))),
            Msg::ConfigFile(None),
            Msg::ConfigSaved {
                key: s("language"),
                value: s("ja"),
                path: s("/c.json"),
            },
            Msg::ConfigRemoved { key: s("language") },
            Msg::ErrExists(s("/o.md")),
            Msg::ErrInsideSource(s("/o.md")),
            Msg::Exported(s("/o.md")),
            Msg::ErrIo(s("io")),
            Msg::ErrParse(s("pe")),
            Msg::ColSource,
            Msg::ColId,
            Msg::ColUpdated,
            Msg::ColMessages,
            Msg::ColTitle,
            Msg::NoSessions,
            Msg::ColTime,
            Msg::ColRole,
            Msg::ColSnippet,
            Msg::RoleUser,
            Msg::RoleAssistant,
            Msg::NoHits,
            Msg::IndexEmptyHint,
            Msg::IndexProgress {
                tool: s("claude"),
                done: 10,
                total: 30,
            },
            Msg::IndexSynced {
                tool: s("claude"),
                added: 1,
                updated: 2,
                removed: 3,
                unchanged: 4,
                skipped: 5,
            },
            Msg::IndexCleared(s("/i.db")),
            Msg::ErrNoDataDir,
            Msg::ErrIndexInsideSource(s("/i.db")),
            Msg::Help,
        ]
    }

    #[test]
    fn every_message_renders_in_every_language() {
        for m in samples() {
            for lang in [Language::En, Language::Ja] {
                assert!(!m.render(lang).trim().is_empty(), "{m:?} / {lang:?}");
            }
        }
    }

    #[test]
    fn embedded_values_appear_in_both_languages() {
        for lang in [Language::En, Language::Ja] {
            assert!(
                Msg::ErrNotFound("abc123".into())
                    .render(lang)
                    .contains("abc123")
            );
            assert!(
                Msg::UsageUnknownArg("--zzz".into())
                    .render(lang)
                    .contains("--zzz")
            );
            assert!(Msg::MoreWarnings(42).render(lang).contains("42"));
        }
    }

    #[test]
    fn languages_differ() {
        assert_ne!(
            Msg::NoSessions.render(Language::En),
            Msg::NoSessions.render(Language::Ja)
        );
    }

    #[test]
    fn warnings_localize_known_codes_and_fall_back_for_other() {
        let known = Msg::Warning {
            code: WarningCode::NulLines,
            args: vec!["7".into()],
            fallback: "ENGLISH FALLBACK".into(),
        };
        let ja = known.render(Language::Ja);
        assert!(ja.contains('7') && !ja.contains("ENGLISH FALLBACK"), "{ja}");
        let other = Msg::Warning {
            code: WarningCode::Other,
            args: vec![],
            fallback: "ENGLISH FALLBACK".into(),
        };
        assert_eq!(other.render(Language::Ja), "ENGLISH FALLBACK");
        assert_eq!(other.render(Language::En), "ENGLISH FALLBACK");
        // A known code with missing args must not panic.
        let short = Msg::Warning {
            code: WarningCode::DuplicateSessionId,
            args: vec![],
            fallback: "fb".into(),
        };
        assert!(!short.render(Language::Ja).is_empty());
    }
}
