use std::fmt;
use std::path::PathBuf;

/// Errors from writing, backing up and restoring.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// An I/O failure.
    Io(std::io::Error),
    /// A path would leave the storage root.
    OutsideRoot(PathBuf),
    /// Files that must not be overwritten already exist (paths relative to the root).
    AlreadyExists(Vec<PathBuf>),
    /// A file to back up does not exist.
    NotFound(PathBuf),
    /// A backup or manifest is damaged (a hash does not match, bad JSON, ...).
    Corrupt(String),
    /// A manifest or record has a `schema_version` this version cannot read.
    UnsupportedVersion(u64),
    /// A source file kept changing while it was copied.
    Unstable(PathBuf),
    /// No backup matches the given id.
    NoSuchBackup(String),
    /// Several backups match the given id prefix (up to 5 are listed).
    Ambiguous(Vec<String>),
    /// A write failed and the rollback could not undo everything.
    RollbackIncomplete {
        cause: String,
        left: Vec<PathBuf>,
        backup: Option<String>,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::OutsideRoot(p) => write!(f, "path is outside the storage root: {}", p.display()),
            Error::AlreadyExists(p) => write!(f, "already exists: {}", join(p)),
            Error::NotFound(p) => write!(f, "not found: {}", p.display()),
            Error::Corrupt(m) => write!(f, "damaged data: {m}"),
            Error::UnsupportedVersion(v) => write!(f, "unsupported schema_version: {v}"),
            Error::Unstable(p) => write!(f, "file kept changing while copying: {}", p.display()),
            Error::NoSuchBackup(id) => write!(f, "no such backup: {id}"),
            Error::Ambiguous(ids) => write!(f, "ambiguous backup id: {}", ids.join(", ")),
            Error::RollbackIncomplete {
                cause,
                left,
                backup,
            } => {
                write!(f, "{cause}; rollback incomplete, left: {}", join(left))?;
                if let Some(b) = backup {
                    write!(f, " (backup: {b})")?;
                }
                Ok(())
            }
        }
    }
}

fn join(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
