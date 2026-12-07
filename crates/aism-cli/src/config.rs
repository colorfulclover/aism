//! The aism config file and the choice of display language (ADR-0008).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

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

type Object = serde_json::Map<String, serde_json::Value>;

enum ReadError {
    /// The file exists but could not be read.
    Io(io::Error),
    /// The content is not a JSON object.
    Invalid(String),
}

impl ReadError {
    fn detail(&self) -> String {
        match self {
            ReadError::Io(e) => e.to_string(),
            ReadError::Invalid(d) => d.clone(),
        }
    }
}

/// The whole file as a JSON object. `Ok(None)` when the file does not exist.
fn read_object(path: &Path) -> Result<Option<Object>, ReadError> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(ReadError::Io(e)),
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::Value::Object(map)) => Ok(Some(map)),
        Ok(_) => Err(ReadError::Invalid("not a JSON object".into())),
        Err(e) => Err(ReadError::Invalid(e.to_string())),
    }
}

/// The directory of the search index (ADR-0012): `AISM_DATA_DIR`, then
/// `XDG_DATA_HOME/aism`, `~/.local/share/aism`, `%LOCALAPPDATA%\\aism`.
pub fn data_dir(env: &Env) -> Option<PathBuf> {
    if let Some(d) = env.get("AISM_DATA_DIR") {
        Some(PathBuf::from(d))
    } else if let Some(x) = env.get("XDG_DATA_HOME") {
        Some(PathBuf::from(x).join("aism"))
    } else if let Some(h) = env.get("HOME") {
        Some(PathBuf::from(h).join(".local").join("share").join("aism"))
    } else {
        env.get("LOCALAPPDATA")
            .map(|a| PathBuf::from(a).join("aism"))
    }
}

/// Reads the config. A missing file is an empty config; a broken one is
/// ignored and reported as a warning.
pub fn load(env: &Env) -> (Config, Vec<Msg>) {
    let Some(path) = config_path(env) else {
        return (Config::default(), Vec::new());
    };
    match read_object(&path) {
        Ok(None) => (Config::default(), Vec::new()),
        Ok(Some(map)) => {
            let language = map
                .get("language")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            (Config { language }, Vec::new())
        }
        Err(e) => (
            Config::default(),
            vec![Msg::ConfigBroken {
                path: path.display().to_string(),
                detail: e.detail(),
            }],
        ),
    }
}

/// Why the config could not be changed.
#[derive(Debug)]
pub enum SaveError {
    /// No directory for the file can be determined from the environment.
    NoLocation,
    /// The existing file is unreadable or not valid; it is left untouched.
    Broken {
        path: PathBuf,
        detail: String,
    },
    Io {
        path: PathBuf,
        error: io::Error,
    },
}

/// The code written to the file for `language`.
pub fn language_code(language: Language) -> &'static str {
    match language {
        Language::Ja => "ja",
        _ => "en",
    }
}

/// Sets (`Some`) or removes (`None`) the saved language. Other keys in the
/// file are kept. The file is replaced through a temporary file in the same
/// directory, so an interrupted write cannot leave a half-written config.
pub fn save_language(env: &Env, language: Option<Language>) -> Result<PathBuf, SaveError> {
    let path = config_path(env).ok_or(SaveError::NoLocation)?;
    let io_err = |error| SaveError::Io {
        path: path.clone(),
        error,
    };
    let mut map = match read_object(&path) {
        Ok(m) => m.unwrap_or_default(),
        Err(ReadError::Invalid(detail)) => {
            return Err(SaveError::Broken {
                path: path.clone(),
                detail,
            });
        }
        Err(ReadError::Io(e)) => return Err(io_err(e)),
    };
    map.insert("schema_version".into(), 1.into());
    match language {
        Some(l) => {
            map.insert("language".into(), language_code(l).into());
        }
        None => {
            map.remove("language");
        }
    }
    let mut text = serde_json::to_string_pretty(&map).unwrap_or_default();
    text.push('\n');

    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(io_err)?;
    let tmp = dir.join(format!(".config.json.tmp.{}", std::process::id()));
    let written = fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, &path));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(e));
    }
    Ok(path)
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
