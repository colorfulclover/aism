use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use aism_core::RenderedFile;

use crate::backup::{BackupId, BackupMeta, BackupStore};
use crate::util::{create_private, mode_of, set_mode, sha256_hex, temp_name};
use crate::{Error, Result, Root};

/// What a write did. Paths are relative to the root.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WriteReport {
    pub written: Vec<PathBuf>,
    pub replaced: Vec<PathBuf>,
    pub backup: Option<BackupId>,
}

/// One file to place, with the bytes and (on Unix) the permissions it should get.
pub(crate) struct Item {
    pub rel: PathBuf,
    pub bytes: Vec<u8>,
    pub mode: Option<u32>,
}

pub(crate) enum Existing {
    /// Any existing file stops the whole write.
    Refuse,
    /// Existing files are backed up first, then replaced.
    Replace,
}

/// Creates new files. If any of them already exists, nothing is written.
pub fn write_new(root: &Root, files: &[RenderedFile]) -> Result<WriteReport> {
    let items = to_items(files);
    apply(root, &items, Existing::Refuse, &mut |_| Ok(None))
}

/// Writes files, replacing existing ones after backing them up.
///
/// The backup is made before anything is touched; if it fails, nothing is replaced.
pub fn replace(
    root: &Root,
    files: &[RenderedFile],
    store: &BackupStore,
    meta: BackupMeta,
) -> Result<WriteReport> {
    let items = to_items(files);
    apply(root, &items, Existing::Replace, &mut |existing| {
        store.create(root, existing, meta.clone()).map(Some)
    })
}

fn to_items(files: &[RenderedFile]) -> Vec<Item> {
    files
        .iter()
        .map(|f| Item {
            rel: f.relative_path.clone(),
            bytes: f.bytes.clone(),
            mode: None,
        })
        .collect()
}

struct Replaced {
    full: PathBuf,
    original: Vec<u8>,
    mode: Option<u32>,
}

#[derive(Default)]
struct Undo {
    created_dirs: Vec<PathBuf>,
    temps: Vec<PathBuf>,
    committed_new: Vec<PathBuf>,
    replaced: Vec<Replaced>,
}

/// The shared write path (ADR-0018). `before_replace` receives the relative
/// paths of existing files, before any is touched, and may return a backup id.
pub(crate) fn apply(
    root: &Root,
    items: &[Item],
    existing_policy: Existing,
    before_replace: &mut dyn FnMut(&[PathBuf]) -> Result<Option<BackupId>>,
) -> Result<WriteReport> {
    // 1. Check every path before touching anything.
    let mut fulls = Vec::with_capacity(items.len());
    for item in items {
        let full = root.join(&item.rel)?;
        if fulls.contains(&full) {
            return Err(Error::Corrupt(format!(
                "duplicate path: {}",
                item.rel.display()
            )));
        }
        fulls.push(full);
    }
    let existing: Vec<usize> = (0..items.len())
        .filter(|&i| fs::symlink_metadata(&fulls[i]).is_ok())
        .collect();
    let existing_rels: Vec<PathBuf> = existing.iter().map(|&i| items[i].rel.clone()).collect();

    // 2. Existing files: refuse, or back them up first.
    let mut backup = None;
    if !existing.is_empty() {
        match existing_policy {
            Existing::Refuse => return Err(Error::AlreadyExists(existing_rels)),
            Existing::Replace => backup = before_replace(&existing_rels)?,
        }
    }
    let mut originals: HashMap<usize, (Vec<u8>, Option<u32>)> = HashMap::new();
    for &i in &existing {
        let bytes = fs::read(&fulls[i])?;
        let mode = fs::metadata(&fulls[i]).ok().and_then(|m| mode_of(&m));
        originals.insert(i, (bytes, mode));
    }

    // 3. Write, commit, verify. Undo everything on failure.
    let mut undo = Undo::default();
    match try_apply(root, items, &fulls, &originals, &mut undo) {
        Ok(()) => Ok(WriteReport {
            written: (0..items.len())
                .filter(|i| !existing.contains(i))
                .map(|i| items[i].rel.clone())
                .collect(),
            replaced: existing_rels,
            backup,
        }),
        Err(cause) => {
            let left = rollback(&mut undo);
            if left.is_empty() {
                Err(cause)
            } else {
                Err(Error::RollbackIncomplete {
                    cause: cause.to_string(),
                    left,
                    backup: backup.map(|b| b.0),
                })
            }
        }
    }
}

fn try_apply(
    root: &Root,
    items: &[Item],
    fulls: &[PathBuf],
    originals: &HashMap<usize, (Vec<u8>, Option<u32>)>,
    undo: &mut Undo,
) -> Result<()> {
    // Parent directories, then a temporary file next to each destination.
    let mut temps = Vec::with_capacity(items.len());
    for (item, full) in items.iter().zip(fulls) {
        let parent = full.parent().unwrap_or(root.path());
        make_dirs(parent, root.path(), &mut undo.created_dirs)?;
        let tmp = parent.join(temp_name());
        undo.temps.push(tmp.clone());
        create_private(&tmp, &item.bytes)?;
        if let Some(mode) = item.mode {
            set_mode(&tmp, mode)?;
        }
        temps.push(tmp);
    }
    // Commit.
    for (i, (full, tmp)) in fulls.iter().zip(&temps).enumerate() {
        if let Some((original, mode)) = originals.get(&i) {
            undo.replaced.push(Replaced {
                full: full.clone(),
                original: original.clone(),
                mode: *mode,
            });
            fs::rename(tmp, full)?;
        } else {
            match fs::hard_link(tmp, full) {
                Ok(()) => {
                    undo.committed_new.push(full.clone());
                    let _ = fs::remove_file(tmp);
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    return Err(Error::AlreadyExists(vec![items[i].rel.clone()]));
                }
                Err(_) => {
                    // The file system has no hard links: check, then rename.
                    if fs::symlink_metadata(full).is_ok() {
                        return Err(Error::AlreadyExists(vec![items[i].rel.clone()]));
                    }
                    fs::rename(tmp, full)?;
                    undo.committed_new.push(full.clone());
                }
            }
        }
    }
    verify_written(items, fulls)
}

/// Reads every written file back and compares it with what was meant to be written.
fn verify_written(items: &[Item], fulls: &[PathBuf]) -> Result<()> {
    for (item, full) in items.iter().zip(fulls) {
        let written = fs::read(full)?;
        if sha256_hex(&written) != sha256_hex(&item.bytes) {
            return Err(Error::Corrupt(format!(
                "written file does not match: {}",
                item.rel.display()
            )));
        }
    }
    Ok(())
}

/// Creates the missing directories under `parent`, remembering which ones were new.
fn make_dirs(parent: &Path, root: &Path, created: &mut Vec<PathBuf>) -> Result<()> {
    let mut missing = Vec::new();
    let mut p = parent;
    while !p.exists() {
        missing.push(p.to_path_buf());
        match p.parent() {
            Some(up) if up.starts_with(root) => p = up,
            _ => break,
        }
    }
    for dir in missing.into_iter().rev() {
        fs::create_dir(&dir)?;
        created.push(dir);
    }
    Ok(())
}

/// Undoes a failed write. Returns the paths that could not be cleaned up.
fn rollback(undo: &mut Undo) -> Vec<PathBuf> {
    let mut left = Vec::new();
    for path in &undo.committed_new {
        if fs::remove_file(path).is_err() && path.exists() {
            left.push(path.clone());
        }
    }
    for r in &undo.replaced {
        let restore = || -> Result<()> {
            let tmp = r.full.with_file_name(temp_name());
            create_private(&tmp, &r.original)?;
            if let Some(mode) = r.mode {
                set_mode(&tmp, mode)?;
            }
            fs::rename(&tmp, &r.full)?;
            Ok(())
        };
        if restore().is_err() {
            left.push(r.full.clone());
        }
    }
    for tmp in &undo.temps {
        if fs::remove_file(tmp).is_err() && tmp.exists() {
            left.push(tmp.clone());
        }
    }
    for dir in undo.created_dirs.iter().rev() {
        let _ = fs::remove_dir(dir);
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aism-writer-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn verification_catches_a_file_that_differs() {
        let d = tmp("verify");
        fs::write(d.join("a"), b"changed").unwrap();
        let items = [Item {
            rel: "a".into(),
            bytes: b"meant".to_vec(),
            mode: None,
        }];
        assert!(matches!(
            verify_written(&items, &[d.join("a")]),
            Err(Error::Corrupt(_))
        ));
        fs::write(d.join("a"), b"meant").unwrap();
        assert!(verify_written(&items, &[d.join("a")]).is_ok());
    }

    #[test]
    fn rollback_removes_new_files_restores_replaced_ones_and_removes_made_dirs() {
        let d = tmp("rollback");
        let made = d.join("made");
        fs::create_dir(&made).unwrap();
        fs::write(made.join("new"), b"new").unwrap();
        fs::write(d.join("old"), b"half-written").unwrap();
        fs::write(d.join(".tmp1"), b"t").unwrap();
        let mut undo = Undo {
            created_dirs: vec![made.clone()],
            temps: vec![d.join(".tmp1")],
            committed_new: vec![made.join("new")],
            replaced: vec![Replaced {
                full: d.join("old"),
                original: b"original".to_vec(),
                mode: None,
            }],
        };
        let left = rollback(&mut undo);
        assert!(left.is_empty(), "{left:?}");
        assert!(!made.exists(), "the new file and its directory are gone");
        assert!(!d.join(".tmp1").exists());
        assert_eq!(fs::read(d.join("old")).unwrap(), b"original");
    }

    #[test]
    fn rollback_keeps_a_directory_that_is_not_empty() {
        let d = tmp("rollback-keep");
        let made = d.join("made");
        fs::create_dir(&made).unwrap();
        fs::write(made.join("someone-elses"), b"x").unwrap();
        let mut undo = Undo {
            created_dirs: vec![made.clone()],
            ..Undo::default()
        };
        rollback(&mut undo);
        assert!(made.join("someone-elses").exists());
    }

    #[test]
    fn rollback_reports_what_it_could_not_undo() {
        let d = tmp("rollback-left");
        // A "new file" that is really a non-empty directory cannot be removed as a file.
        let blocker = d.join("blocker");
        fs::create_dir(&blocker).unwrap();
        fs::write(blocker.join("x"), b"x").unwrap();
        let mut undo = Undo {
            committed_new: vec![blocker.clone()],
            ..Undo::default()
        };
        assert_eq!(rollback(&mut undo), vec![blocker]);
    }
}
