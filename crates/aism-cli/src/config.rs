//! The aism config file and the choice of display language (ADR-0008).

use std::fs;
use std::io;
use std::path::PathBuf;

use aism_export::Language;

use crate::env::Env;
use crate::messages::Msg;

#[derive(Debug, Clone, Default)]
pub struct Config {
    /// The saved `language` value, as written (may be unsupported).
    pub language: Option<String>,
}

/// The config file location, or `None` when no base directory is known.
pub fn config_path(env: &Env) -> Option<PathBuf> {
    let dir = if let Some(d) = env.get("AISM_CONFIG_DIR") {
        PathBuf::from(d)
    } else if let Some(x) = env.get("XDG_CONFIG_HOME") {
        PathBuf::from(x).join("aism")
    } else if let Some(h) = env.get("HOME") {
        PathBuf::from(h).join(".config").join("aism")
    } else {
        PathBuf::from(env.get("APPDATA")?).join("aism")
    };
    Some(dir.join("config.json"))
}

/// Reads the config. A missing file is an empty config; a broken one is
/// ignored and reported as a warning.
pub fn load(env: &Env) -> (Config, Vec<Msg>) {
    let Some(path) = config_path(env) else {
        return (Config::default(), Vec::new());
    };
    let broken = |detail: String| {
        (
            Config::default(),
            vec![Msg::ConfigBroken {
                path: path.display().to_string(),
                detail,
            }],
        )
    };
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Config::default(), Vec::new()),
        Err(e) => return broken(e.to_string()),
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::Value::Object(map)) => {
            let language = map
                .get("language")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            (Config { language }, Vec::new())
        }
        Ok(_) => broken("not a JSON object".into()),
        Err(e) => broken(e.to_string()),
    }
}

/// Where the effective language came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangSource {
    Flag,
    EnvVar,
    ConfigFile,
    Locale,
    Default,
}

/// `--lang` > `AISM_LANG` > config file > OS locale > English.
/// Values that cannot be read are skipped.
pub fn resolve_language(
    flag: Option<Language>,
    env: &Env,
    config: &Config,
) -> (Language, LangSource) {
    if let Some(l) = flag {
        return (l, LangSource::Flag);
    }
    if let Some(l) = env.get("AISM_LANG").and_then(Language::parse) {
        return (l, LangSource::EnvVar);
    }
    if let Some(l) = config.language.as_deref().and_then(Language::parse) {
        return (l, LangSource::ConfigFile);
    }
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|n| env.get(n));
    if let Some(l) = locale.and_then(Language::parse) {
        return (l, LangSource::Locale);
    }
    (Language::En, LangSource::Default)
}
