use std::fmt;

/// Errors produced by aism core and its adapters.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// An I/O failure while reading or writing.
    Io(std::io::Error),
    /// The requested session does not exist.
    NotFound(String),
    /// The source data could not be understood.
    Parse(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::NotFound(id) => write!(f, "session not found: {id}"),
            Error::Parse(msg) => write!(f, "parse error: {msg}"),
        }
    }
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
