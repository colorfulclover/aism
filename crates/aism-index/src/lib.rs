//! A local search index for aism sessions (ADR-0012, ADR-0013).
//!
//! The index is a cache that can be rebuilt from the sessions at any time.
//! It holds the text of user and assistant messages only. Nothing here writes
//! to the sessions it reads.

mod error;
mod schema;
mod search;
mod snippet;
mod sync;

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;

use aism_core::{Result, Role, SessionId, SessionSource, Timestamp, Warning, WarningCode};
use rusqlite::Connection;

use error::{db, io_err};

/// An open index.
pub struct Index {
    conn: Connection,
}

/// An opened index and what happened while opening it.
#[non_exhaustive]
pub struct Opened {
    pub index: Index,
    /// A warning when an unusable file was deleted and created again.
    pub warnings: Vec<Warning>,
}

/// What `sync` changed.
#[derive(Debug, Default, Clone, PartialEq)]
#[non_exhaustive]
pub struct SyncReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub unchanged: usize,
    /// Sessions that could not be read and kept their previous state.
    pub skipped: usize,
    pub warnings: Vec<Warning>,
}

/// What to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Query {
    /// Every term must appear in the same message.
    pub terms: Vec<String>,
    pub source: Option<String>,
    pub limit: usize,
}

impl Query {
    pub fn new(terms: Vec<String>) -> Self {
        Query {
            terms,
            source: None,
            limit: 20,
        }
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }
}

/// One matching message.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Hit {
    pub source: String,
    pub id: SessionId,
    pub title: Option<String>,
    /// Position in `Session::messages`.
    pub index: usize,
    pub role: Role,
    pub at: Option<Timestamp>,
    pub snippet: String,
}

/// How much the index holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Counts {
    pub sessions: usize,
    pub texts: usize,
}

impl Index {
    /// Opens the index at `path`, creating it (and its directory) if needed.
    /// A file with another version or policy, or one that is damaged, is
    /// deleted and created again, with a warning.
    pub fn open(path: &Path) -> Result<Opened> {
        prepare_directory(path)?;
        let mut warnings = Vec::new();
        let existed = path.exists();
        if existed {
            match open_checked(path) {
                Ok(conn) => {
                    return Ok(Opened {
                        index: Index { conn },
                        warnings,
                    });
                }
                Err(reason) => {
                    warnings.push(
                        Warning::coded(
                            WarningCode::IndexRebuilt,
                            vec![reason.to_string()],
                            format!("the search index was rebuilt ({reason})"),
                        )
                        .at(path.display().to_string()),
                    );
                    Index::clear(path)?;
                }
            }
        }
        create_private_file(path).map_err(io_err)?;
        let conn = Connection::open(path).map_err(db)?;
        configure(&conn)?;
        schema::create(&conn).map_err(db)?;
        Ok(Opened {
            index: Index { conn },
            warnings,
        })
    }

    /// Brings the sessions of one tool up to date. `name` identifies the tool
    /// in the index. Only sessions whose (updated time, message count) changed
    /// are read again. Sessions of the same tool that are no longer listed are
    /// removed; other tools are left alone. If listing fails, nothing changes.
    pub fn sync(
        &mut self,
        name: &str,
        source: &dyn SessionSource,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<SyncReport> {
        sync::run(&mut self.conn, name, source, progress)
    }

    /// Finds messages that contain every term.
    pub fn search(&self, query: &Query) -> Result<Vec<Hit>> {
        search::run(&self.conn, query)
    }

    pub fn counts(&self) -> Result<Counts> {
        let n = |sql: &str| -> Result<usize> {
            let v: i64 = self.conn.query_row(sql, [], |r| r.get(0)).map_err(db)?;
            Ok(usize::try_from(v).unwrap_or(0))
        };
        Ok(Counts {
            sessions: n("SELECT count(*) FROM sessions")?,
            texts: n("SELECT count(*) FROM texts")?,
        })
    }

    /// Deletes the index file and its side files. A missing file is fine.
    pub fn clear(path: &Path) -> Result<()> {
        for suffix in ["", "-journal", "-wal", "-shm"] {
            let mut p = path.as_os_str().to_owned();
            p.push(suffix);
            match fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_err(e)),
            }
        }
        Ok(())
    }
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(db)?;
    conn.pragma_update(None, "foreign_keys", true).map_err(db)
}

/// Opens an existing file and checks it. `Err` carries the reason it cannot be used.
fn open_checked(path: &Path) -> std::result::Result<Connection, &'static str> {
    let conn = Connection::open(path).map_err(|_| "corrupt")?;
    schema::check(&conn).map_err(|p| p.reason())?;
    configure(&conn).map_err(|_| "corrupt")?;
    Ok(conn)
}

/// Creates the parent directory. A directory created here is private (0700).
fn prepare_directory(path: &Path) -> Result<()> {
    let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) else {
        return Ok(());
    };
    if dir.exists() {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(io_err)?;
    set_private(dir, 0o700).map_err(io_err)
}

/// Creates an empty file only the owner can read, before SQLite writes to it.
fn create_private_file(path: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map(|_| ())
}

#[cfg(unix)]
fn set_private(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_private(_: &Path, _: u32) -> io::Result<()> {
    Ok(())
}
