mod common;

use std::fs;
use std::path::PathBuf;

use aism_core::{Error, SessionId};
use aism_source_claude::ClaudeCodeSource;
use common::{TempDir, USER_ROW};

fn id(s: &str) -> SessionId {
    SessionId(s.into())
}

/// Paths in the order the library returns them (sorted by path components).
fn rels(v: &[&str]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = v.iter().map(PathBuf::from).collect();
    paths.sort();
    paths
}

#[test]
fn the_transcript_and_everything_beside_it_are_listed() {
    let d = TempDir::new();
    d.session("p1", "abc", USER_ROW.as_bytes());
    d.session("p1", "other", USER_ROW.as_bytes());
    for (rel, body) in [
        ("p1/abc/custom-title.json", "{}"),
        ("p1/abc/subagents/agent-1.jsonl", "x"),
        ("p1/abc/subagents/agent-1.meta.json", "{}"),
        ("p1/other/custom-title.json", "{}"),
    ] {
        let path = d.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let files = ClaudeCodeSource::new(d.path())
        .session_files(&id("abc"))
        .unwrap();
    assert_eq!(
        files,
        rels(&[
            "p1/abc.jsonl",
            "p1/abc/custom-title.json",
            "p1/abc/subagents/agent-1.jsonl",
            "p1/abc/subagents/agent-1.meta.json",
        ])
    );
}

#[test]
fn a_session_without_a_companion_directory_is_just_its_transcript() {
    let d = TempDir::new();
    d.session("p1", "abc", USER_ROW.as_bytes());
    let files = ClaudeCodeSource::new(d.path())
        .session_files(&id("abc"))
        .unwrap();
    assert_eq!(files, rels(&["p1/abc.jsonl"]));
}

#[test]
fn the_same_id_in_two_projects_lists_both() {
    let d = TempDir::new();
    d.session("p1", "abc", USER_ROW.as_bytes());
    d.session("p2", "abc", USER_ROW.as_bytes());
    let files = ClaudeCodeSource::new(d.path())
        .session_files(&id("abc"))
        .unwrap();
    assert_eq!(files, rels(&["p1/abc.jsonl", "p2/abc.jsonl"]));
}

#[test]
fn unknown_and_unsafe_ids_are_not_found() {
    let d = TempDir::new();
    d.session("p1", "abc", USER_ROW.as_bytes());
    let source = ClaudeCodeSource::new(d.path());
    for bad in ["zzz", "", "..", "../abc", "p1/abc"] {
        assert!(
            matches!(source.session_files(&id(bad)), Err(Error::NotFound(_))),
            "{bad:?}"
        );
    }
    let missing = ClaudeCodeSource::new(d.path().join("nope"));
    assert!(matches!(
        missing.session_files(&id("abc")),
        Err(Error::NotFound(_))
    ));
}

#[cfg(unix)]
#[test]
fn symbolic_links_inside_the_companion_directory_are_not_followed() {
    let d = TempDir::new();
    d.session("p1", "abc", USER_ROW.as_bytes());
    let outside = TempDir::new();
    fs::write(outside.path().join("secret"), "s").unwrap();
    let companion = d.path().join("p1/abc");
    fs::create_dir_all(&companion).unwrap();
    std::os::unix::fs::symlink(outside.path(), companion.join("dir-link")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret"), companion.join("file-link")).unwrap();
    let files = ClaudeCodeSource::new(d.path())
        .session_files(&id("abc"))
        .unwrap();
    assert_eq!(files, rels(&["p1/abc.jsonl"]));
}
