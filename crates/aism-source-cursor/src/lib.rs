//! Cursor (GUI and CLI) session source for aism.
//!
//! Reads the SQLite stores that Cursor keeps (ADR-0015): the CLI's
//! `~/.cursor/chats/*/*/store.db` and the GUI's
//! `<app data>/User/globalStorage/state.vscdb`. Originals are never written;
//! a store with a pending write-ahead log is read through a private copy
//! (ADR-0016).

mod backend;
mod cli_assemble;
mod cli_store;
mod gui_assemble;
mod gui_store;
mod protobuf;
mod snapshot;
mod summary;
mod text;
mod warn;

use std::cmp::Reverse;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use aism_core::{
    Collected, Error, Result, Session, SessionId, SessionSource, SessionSummary, Warning,
    WarningCode,
};

use backend::Backend;
use cli_store::CliBackend;
use gui_store::GuiBackend;
use snapshot::Snapshots;

/// The two places Cursor keeps data.
#[derive(Debug, Clone)]
pub struct CursorDirs {
    /// The CLI directory (`~/.cursor`).
    pub cli: PathBuf,
    /// The application data directory (the one that holds `User/`).
    pub app: PathBuf,
}

/// The operating system the default locations are chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Linux,
    Windows,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// The default locations. `home` is the home directory (`USERPROFILE` on
/// Windows); `env` reads an environment variable. Only the macOS location is
/// confirmed on a real machine; Linux and Windows follow public reports.
pub fn default_dirs(
    os: Os,
    home: Option<PathBuf>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<CursorDirs> {
    let home = home.ok_or_else(|| {
        Error::Io(io::Error::new(
            io::ErrorKind::NotFound,
            "home directory is unknown",
        ))
    })?;
    // A Windows path such as `C:\Users` is not absolute on other systems, so
    // judge it by its drive letter or leading backslash there.
    let is_absolute = |p: &Path| {
        p.is_absolute()
            || (os == Os::Windows && (p.to_string_lossy().contains(':') || p.starts_with("\\")))
    };
    let absolute = |name: &str| {
        env(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| is_absolute(p))
    };
    let app = match os {
        Os::MacOs => home
            .join("Library")
            .join("Application Support")
            .join("Cursor"),
        Os::Linux => absolute("XDG_CONFIG_HOME")
            .unwrap_or_else(|| home.join(".config"))
            .join("Cursor"),
        Os::Windows => absolute("APPDATA")
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("Cursor"),
    };
    Ok(CursorDirs {
        cli: home.join(".cursor"),
        app,
    })
}

/// Reads Cursor conversations from both stores.
pub struct CursorSource {
    dirs: CursorDirs,
    backends: Vec<(&'static str, Box<dyn Backend>)>,
    snapshots: Snapshots,
}

impl CursorSource {
    pub fn new(dirs: CursorDirs) -> Self {
        let backends: Vec<(&'static str, Box<dyn Backend>)> = vec![
            ("cli", Box::new(CliBackend::new(dirs.cli.clone()))),
            ("gui", Box::new(GuiBackend::new(dirs.app.clone()))),
        ];
        CursorSource {
            dirs,
            backends,
            snapshots: Snapshots::default(),
        }
    }

    /// The default locations for the running operating system.
    pub fn from_env(
        home: Option<PathBuf>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Collected<Self>> {
        Ok(Collected::new(Self::new(default_dirs(
            Os::current(),
            home,
            env,
        )?)))
    }

    /// The directories this source reads.
    pub fn dirs(&self) -> &CursorDirs {
        &self.dirs
    }

    pub fn cli_dir(&self) -> &Path {
        &self.dirs.cli
    }

    pub fn app_dir(&self) -> &Path {
        &self.dirs.app
    }
}

impl SessionSource for CursorSource {
    fn name(&self) -> &str {
        "cursor"
    }

    fn list(&self) -> Result<Collected<Vec<SessionSummary>>> {
        if self.backends.iter().all(|(_, b)| !b.present()) {
            return Ok(
                Collected::new(Vec::new()).with_warnings(vec![Warning::coded(
                    WarningCode::DirectoryNotFound,
                    vec![self.dirs.cli.display().to_string()],
                    format!("directory not found: {}", self.dirs.cli.display()),
                )]),
            );
        }
        let mut warnings = Vec::new();
        let mut summaries: Vec<SessionSummary> = Vec::new();
        let mut seen = HashSet::new();
        for (store, backend) in &self.backends {
            let found = backend.list(&self.snapshots)?;
            warnings.extend(found.warnings);
            for s in found.value {
                if seen.insert(s.id.0.clone()) {
                    summaries.push(s);
                } else {
                    warnings.push(Warning::coded(
                        WarningCode::DuplicateSessionId,
                        vec![s.id.0.clone(), "cli".to_string()],
                        format!("the same session id exists in several places: {} (the {store} copy is ignored)", s.id.0),
                    ));
                }
            }
        }
        summaries.sort_by(|a, b| {
            (Reverse(a.updated_at), &a.id.0).cmp(&(Reverse(b.updated_at), &b.id.0))
        });
        Ok(Collected::new(summaries).with_warnings(warnings))
    }

    fn load(&self, id: &SessionId) -> Result<Collected<Session>> {
        let mut first_error = None;
        for (_, backend) in &self.backends {
            match backend.load(&self.snapshots, &id.0) {
                Ok(Some(c)) => return Ok(c),
                Ok(None) => {}
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        Err(first_error.unwrap_or_else(|| Error::NotFound(id.0.clone())))
    }
}
