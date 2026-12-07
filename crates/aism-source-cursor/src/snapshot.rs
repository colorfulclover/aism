//! How SQLite files are opened (ADR-0016). The originals are never written.
//!
//! - No `-wal`, or an empty one: open the original with `immutable=1`.
//! - A non-empty `-wal`: copy the database and the log into a private
//!   temporary directory and open the copy. If the original changes while it
//!   is copied, try again (3 attempts), then fall back to `immutable=1` and
//!   warn that recent rows may be missing.
//!
//! A copy is made once per file and kept until the `Snapshots` value is
//! dropped; the temporary directory is removed then.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use aism_core::{Warning, WarningCode};
use rusqlite::{Connection, OpenFlags};

const ATTEMPTS: usize = 3;
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A private temporary directory, removed on drop.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    fn new() -> io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("aism-cursor-{}-{nanos}-{n}", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path)?;
        Ok(TempDir(path))
    }

    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Entry {
    path: PathBuf,
    immutable: bool,
    _dir: Option<TempDir>,
}

/// Opens each SQLite file at most once as a snapshot.
#[derive(Default)]
pub(crate) struct Snapshots {
    entries: Mutex<HashMap<PathBuf, Arc<Entry>>>,
}

impl Snapshots {
    /// Opens `original` for reading. `store` names the file in warnings.
    pub(crate) fn open(
        &self,
        original: &Path,
        store: &str,
        warnings: &mut Vec<Warning>,
    ) -> rusqlite::Result<Connection> {
        let entry = {
            let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            match map.get(original) {
                Some(e) => e.clone(),
                None => {
                    let e = Arc::new(create(original, store, warnings, &|_| {}));
                    map.insert(original.to_path_buf(), e.clone());
                    e
                }
            }
        };
        connect(&entry)
    }
}

fn connect(entry: &Entry) -> rusqlite::Result<Connection> {
    let conn = if entry.immutable {
        Connection::open_with_flags(
            immutable_uri(&entry.path),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?
    } else {
        // Reading the log of a copy needs a writable connection; the copy
        // is ours, and `query_only` still forbids changes.
        Connection::open_with_flags(&entry.path, OpenFlags::SQLITE_OPEN_READ_WRITE)?
    };
    conn.execute_batch("PRAGMA query_only = ON;")?;
    Ok(conn)
}

fn wal_of(db: &Path) -> PathBuf {
    let mut s: OsString = db.as_os_str().to_owned();
    s.push("-wal");
    PathBuf::from(s)
}

type Stamp = Option<(u64, Option<SystemTime>)>;

fn stamp(path: &Path) -> Stamp {
    fs::metadata(path)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

/// `hook(attempt)` runs after each copy and before the second stat; tests
/// use it to change the original in the middle of a copy.
fn create(
    original: &Path,
    store: &str,
    warnings: &mut Vec<Warning>,
    hook: &dyn Fn(usize),
) -> Entry {
    let direct = |warn: bool, warnings: &mut Vec<Warning>| {
        if warn {
            warnings.push(
                Warning::coded(
                    WarningCode::SnapshotFallback,
                    vec![store.to_string()],
                    format!("could not copy the {store} database; recent rows may be missing"),
                )
                .at(store.to_string()),
            );
        }
        Entry {
            path: original.to_path_buf(),
            immutable: true,
            _dir: None,
        }
    };
    let wal = wal_of(original);
    if stamp(&wal).is_none_or(|(len, _)| len == 0) {
        return direct(false, warnings);
    }
    let Ok(dir) = TempDir::new() else {
        return direct(true, warnings);
    };
    let copy = dir.0.join("copy.db");
    for attempt in 0..ATTEMPTS {
        let before = (stamp(original), stamp(&wal));
        let copied = fs::copy(original, &copy)
            .and_then(|_| fs::copy(&wal, wal_of(&copy)))
            .is_ok();
        hook(attempt);
        if !copied {
            return direct(true, warnings);
        }
        if before == (stamp(original), stamp(&wal)) {
            return Entry {
                path: copy,
                immutable: false,
                _dir: Some(dir),
            };
        }
    }
    direct(true, warnings)
}

/// `file:` URI with every byte outside `[A-Za-z0-9/._~-]` percent-encoded.
fn immutable_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file:");
    if !text.starts_with('/') {
        uri.push('/'); // Windows drive paths: file:/C:/...
    }
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"/._~-".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri.push_str("?mode=ro&immutable=1");
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> TempDir {
        TempDir::new().unwrap()
    }

    /// A WAL-mode database whose log is still pending. The returned
    /// connection must stay open, or SQLite folds the log back in.
    fn db_with_pending_wal(dir: &Path) -> (PathBuf, Connection) {
        let path = dir.join("t.db");
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
             CREATE TABLE t(v INTEGER); INSERT INTO t VALUES (1);",
        )
        .unwrap();
        (path, c)
    }

    fn count(c: &Connection) -> i64 {
        c.query_row("SELECT count(*) FROM t", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn uri_encodes_spaces_and_marks_the_file_immutable() {
        let u = immutable_uri(Path::new("/a b/c%d?e#f.db"));
        assert_eq!(u, "file:/a%20b/c%25d%3Fe%23f.db?mode=ro&immutable=1");
        assert_eq!(
            immutable_uri(Path::new("C:\\x\\y.db")),
            "file:/C%3A/x/y.db?mode=ro&immutable=1"
        );
    }

    #[test]
    fn without_a_log_the_original_is_opened_directly() {
        let d = scratch();
        let path = d.path().join("t.db");
        let c = Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE t(v); INSERT INTO t VALUES (1);")
            .unwrap();
        drop(c);
        let mut w = Vec::new();
        let snaps = Snapshots::default();
        let conn = snaps.open(&path, "gui", &mut w).unwrap();
        assert_eq!(count(&conn), 1);
        assert!(w.is_empty());
        let map = snaps.entries.lock().unwrap();
        assert!(map[&path].immutable);
    }

    #[test]
    fn a_pending_log_is_read_through_a_copy_that_is_removed_on_drop() {
        let d = scratch();
        let (path, live) = db_with_pending_wal(d.path());
        let wal_len = fs::metadata(wal_of(&path)).unwrap().len();
        assert!(wal_len > 0, "the log must be pending for this test");

        let mut w = Vec::new();
        let snaps = Snapshots::default();
        let conn = snaps.open(&path, "cli", &mut w).unwrap();
        assert_eq!(count(&conn), 1, "the row exists only in the log");
        assert!(w.is_empty());
        let copy_dir = {
            let map = snaps.entries.lock().unwrap();
            let e = &map[&path];
            assert!(!e.immutable);
            e.path.parent().unwrap().to_path_buf()
        };
        // Reads are cached: a second open reuses the same copy.
        let again = snaps.open(&path, "cli", &mut w).unwrap();
        assert_eq!(count(&again), 1);
        assert_eq!(snaps.entries.lock().unwrap().len(), 1);
        // The copy refuses writes.
        assert!(conn.execute("INSERT INTO t VALUES (2)", []).is_err());
        drop((conn, again));
        assert!(copy_dir.exists());
        drop(snaps);
        assert!(!copy_dir.exists(), "temporary directory removed on drop");
        drop(live);
    }

    #[cfg(unix)]
    #[test]
    fn the_temporary_directory_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new().unwrap();
        let mode = fs::metadata(t.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }

    #[test]
    fn the_original_files_are_not_changed() {
        let d = scratch();
        let (path, live) = db_with_pending_wal(d.path());
        let wal = wal_of(&path);
        let before = (
            fs::read(&path).unwrap(),
            fs::read(&wal).unwrap(),
            stamp(&path),
            stamp(&wal),
        );
        let mut w = Vec::new();
        let snaps = Snapshots::default();
        drop(snaps.open(&path, "gui", &mut w).unwrap());
        let after = (
            fs::read(&path).unwrap(),
            fs::read(&wal).unwrap(),
            stamp(&path),
            stamp(&wal),
        );
        assert!(before == after);
        drop(live);
    }

    #[test]
    fn a_log_that_keeps_changing_falls_back_to_the_original_with_a_warning() {
        let d = scratch();
        let (path, live) = db_with_pending_wal(d.path());
        let wal = wal_of(&path);
        let mut w = Vec::new();
        // Every attempt, the "other process" appends to the log.
        let e = create(&path, "gui", &mut w, &|_| {
            let mut f = fs::OpenOptions::new().append(true).open(&wal).unwrap();
            io::Write::write_all(&mut f, b"x").unwrap();
        });
        assert!(e.immutable);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].code, WarningCode::SnapshotFallback);
        assert_eq!(w[0].args, ["gui"]);
        drop(live);
    }

    #[test]
    fn a_change_that_settles_is_retried_and_then_copied() {
        let d = scratch();
        let (path, live) = db_with_pending_wal(d.path());
        let wal = wal_of(&path);
        let mut w = Vec::new();
        // Only the first attempt is disturbed.
        let e = create(&path, "cli", &mut w, &|attempt| {
            if attempt == 0 {
                let mut f = fs::OpenOptions::new().append(true).open(&wal).unwrap();
                io::Write::write_all(&mut f, b"").unwrap();
                f.set_len(f.metadata().unwrap().len() + 1).unwrap();
            }
        });
        // Appended zero bytes after the valid frames are ignored by SQLite.
        assert!(!e.immutable);
        assert!(w.is_empty());
        drop(live);
    }

    #[test]
    fn an_unreadable_original_gives_an_error_not_a_panic() {
        let d = scratch();
        let mut w = Vec::new();
        let snaps = Snapshots::default();
        assert!(
            snaps
                .open(&d.path().join("missing.db"), "gui", &mut w)
                .is_err()
        );
    }
}
