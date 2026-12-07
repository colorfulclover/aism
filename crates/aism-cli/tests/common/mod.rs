#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use aism_cli::{Env, run};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A temporary directory removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aism-cli-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The synthetic projects directory owned by the adapter's tests (read only).
pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../aism-source-claude/tests/fixtures/projects")
}

/// The synthetic Antigravity CLI directory owned by the adapter's tests (read only).
pub fn ag_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../aism-source-antigravity/tests/fixtures/antigravity-cli")
}

pub struct Out {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

/// Runs `aism` with `args` in an environment that has only `vars`.
pub fn aism(args: &[&str], vars: &[(&str, &str)]) -> Out {
    let mut argv = vec!["aism".to_string()];
    argv.extend(args.iter().map(|a| a.to_string()));
    let env = Env::from_pairs(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&argv, &env, &mut out, &mut err);
    Out {
        code,
        stdout: String::from_utf8(out).unwrap(),
        stderr: String::from_utf8(err).unwrap(),
    }
}
