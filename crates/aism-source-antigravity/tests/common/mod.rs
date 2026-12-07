#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A temporary directory removed on drop (std only, no extra dependency).
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aism-ag-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes `bytes` as the transcript of conversation `id` and returns its path.
    pub fn transcript(&self, id: &str, bytes: &[u8]) -> PathBuf {
        let dir = self
            .0
            .join("brain")
            .join(id)
            .join(".system_generated")
            .join("logs");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("transcript_full.jsonl");
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Writes `cache/conversation_metadata.json`.
    pub fn metadata(&self, json: &str) {
        let dir = self.0.join("cache");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("conversation_metadata.json"), json).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/antigravity-cli")
}

pub fn set_mtime(path: &Path, t: SystemTime) {
    let f = fs::File::options().write(true).open(path).unwrap();
    f.set_modified(t).unwrap();
}

/// One transcript row as JSON text.
pub fn row(step: usize, source: &str, kind: &str, status: &str, at: &str, content: &str) -> String {
    format!(
        r#"{{"step_index":{step},"source":"{source}","type":"{kind}","status":"{status}","created_at":"{at}","content":{}}}"#,
        serde_json::to_string(content).unwrap()
    )
}
