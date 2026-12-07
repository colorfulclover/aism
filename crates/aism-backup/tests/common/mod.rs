#![allow(dead_code)]
use std::fs;
use std::path::{Path, PathBuf};

use aism_backup::{BackupMeta, BackupStore, Reason, Root};
use aism_core::RenderedFile;

pub struct Env {
    pub root_dir: PathBuf,
    pub root: Root,
    pub store: BackupStore,
    pub data_dir: PathBuf,
}

pub fn env(name: &str) -> Env {
    let base = std::env::temp_dir().join(format!("aism-bk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let root_dir = base.join("root");
    let data_dir = base.join("data");
    fs::create_dir_all(&root_dir).unwrap();
    fs::create_dir_all(&data_dir).unwrap();
    let root = Root::new(&root_dir).unwrap();
    Env {
        root_dir: fs::canonicalize(&root_dir).unwrap(),
        root,
        store: BackupStore::new(&data_dir),
        data_dir,
    }
}

pub fn meta(reason: Reason) -> BackupMeta {
    BackupMeta {
        reason,
        source: "claude".into(),
        session_id: "1a2b3c4d-5e6f".into(),
        root_kind: "claude-projects".into(),
    }
}

pub fn file(rel: &str, bytes: &[u8]) -> RenderedFile {
    RenderedFile::new(rel, bytes.to_vec())
}

pub fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// All files under `dir`, as relative paths with `/` separators, sorted.
pub fn tree(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}
