use std::io::Write;

use aism_export::Language;

use crate::args::{ConfigAction, ConfigKey};
use crate::config::{self, Config, LangSource, SaveError};
use crate::env::Env;
use crate::messages::Msg;
use crate::output::Reporter;

pub fn run(
    action: &ConfigAction,
    env: &Env,
    config: &Config,
    effective: (Language, LangSource),
    out: &mut dyn Write,
    rep: &mut Reporter<'_>,
) -> u8 {
    match action {
        ConfigAction::Show => {
            let (lang, source) = effective;
            let path = config::config_path(env).map(|p| p.display().to_string());
            let text = format!(
                "{}\n{}\n",
                Msg::ConfigLanguage {
                    code: config::language_code(lang).into(),
                    source
                }
                .render(rep.lang),
                Msg::ConfigFile(path).render(rep.lang)
            );
            crate::finish_write(out.write_all(text.as_bytes()), rep)
        }
        ConfigAction::Get {
            key: ConfigKey::Language,
        } => {
            let text = config
                .language
                .as_deref()
                .map(|v| format!("{v}\n"))
                .unwrap_or_default();
            crate::finish_write(out.write_all(text.as_bytes()), rep)
        }
        ConfigAction::Set {
            key: ConfigKey::Language,
            value,
        } => {
            let Some(language) = Language::parse(value) else {
                rep.usage(Msg::UsageInvalidLang(value.clone()));
                return crate::EXIT_USAGE;
            };
            save(env, Some(language), config::language_code(language), rep)
        }
        ConfigAction::Unset {
            key: ConfigKey::Language,
        } => save(env, None, "", rep),
    }
}

fn save(env: &Env, language: Option<Language>, code: &str, rep: &mut Reporter<'_>) -> u8 {
    match config::save_language(env, language) {
        Ok(path) => {
            let path = path.display().to_string();
            rep.info(match language {
                Some(_) => Msg::ConfigSaved {
                    key: "language".into(),
                    value: code.into(),
                    path,
                },
                None => Msg::ConfigRemoved {
                    key: "language".into(),
                },
            });
            crate::EXIT_OK
        }
        Err(e) => {
            rep.error(match e {
                SaveError::NoLocation => Msg::ErrNoConfigDir,
                SaveError::Broken { path, detail } => Msg::ErrConfigBroken {
                    path: path.display().to_string(),
                    detail,
                },
                SaveError::Io { path, error } => Msg::ErrIo(format!("{}: {error}", path.display())),
            });
            crate::EXIT_ERROR
        }
    }
}
