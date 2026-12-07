//! Creating the index structure and checking that an existing file is usable.

use rusqlite::Connection;

/// Bump when the structure changes. Old files are rebuilt, not migrated.
pub(crate) const VERSION: i64 = 1;
/// What goes into the index. Recorded so a change of policy rebuilds it.
pub(crate) const POLICY: &str = "text";

const CREATE: &str = "
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE sessions(
  rowid INTEGER PRIMARY KEY,
  source TEXT NOT NULL,
  id TEXT NOT NULL,
  title TEXT,
  cwd TEXT,
  started_at INTEGER,
  updated_at INTEGER,
  message_count INTEGER NOT NULL,
  UNIQUE(source, id));
CREATE TABLE texts(
  rowid INTEGER PRIMARY KEY,
  session INTEGER NOT NULL REFERENCES sessions(rowid) ON DELETE CASCADE,
  ord INTEGER NOT NULL,
  role TEXT NOT NULL,
  at INTEGER,
  body TEXT NOT NULL);
CREATE INDEX texts_session ON texts(session);
CREATE VIRTUAL TABLE texts_fts USING fts5(
  body, content='texts', content_rowid='rowid', tokenize='trigram');
CREATE TRIGGER texts_ai AFTER INSERT ON texts BEGIN
  INSERT INTO texts_fts(rowid, body) VALUES (new.rowid, new.body);
END;
CREATE TRIGGER texts_ad AFTER DELETE ON texts BEGIN
  INSERT INTO texts_fts(texts_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
END;
";

pub(crate) fn create(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(CREATE)?;
    conn.execute(
        "INSERT INTO meta(key, value) VALUES ('policy', ?1)",
        [POLICY],
    )?;
    conn.pragma_update(None, "user_version", VERSION)
}

/// Why an existing file cannot be used, if it cannot.
pub(crate) enum Problem {
    Version,
    Policy,
    Corrupt,
}

impl Problem {
    pub(crate) fn reason(&self) -> &'static str {
        match self {
            Problem::Version => "version",
            Problem::Policy => "policy",
            Problem::Corrupt => "corrupt",
        }
    }
}

pub(crate) fn check(conn: &Connection) -> Result<(), Problem> {
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|_| Problem::Corrupt)?;
    if version != VERSION {
        return Err(Problem::Version);
    }
    let policy: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'policy'", [], |r| {
            r.get(0)
        })
        .map_err(|_| Problem::Corrupt)?;
    if policy.as_deref() != Some(POLICY) {
        return Err(Problem::Policy);
    }
    // A full integrity check (`PRAGMA quick_check`) reads the whole file and
    // took over a second on a 100 MB index, on every run. These reads touch
    // the main tables and the full-text index, which is enough to notice a
    // file that is not an index; damage deeper inside shows up as an error
    // from the operation that hits it (`aism index --rebuild` repairs it).
    for sql in [
        "SELECT count(*) FROM sessions",
        "SELECT count(*) FROM texts_fts",
    ] {
        conn.query_row(sql, [], |r| r.get::<_, i64>(0))
            .map_err(|_| Problem::Corrupt)?;
    }
    Ok(())
}
