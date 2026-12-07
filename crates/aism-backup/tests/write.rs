mod common;
use common::*;

use std::fs;
use std::path::PathBuf;

use aism_backup::{Error, Reason, replace, write_new};

#[test]
fn new_files_are_created_with_their_directories() {
    let e = env("new");
    let r = write_new(
        &e.root,
        &[
            file("proj/a.jsonl", b"one"),
            file("proj/sub/b.jsonl", "二".as_bytes()),
        ],
    )
    .unwrap();
    assert_eq!(r.written.len(), 2);
    assert!(r.replaced.is_empty() && r.backup.is_none());
    assert_eq!(fs::read(e.root_dir.join("proj/a.jsonl")).unwrap(), b"one");
    assert_eq!(
        fs::read(e.root_dir.join("proj/sub/b.jsonl")).unwrap(),
        "二".as_bytes()
    );
    assert_eq!(
        tree(&e.root_dir),
        ["proj/a.jsonl", "proj/sub/b.jsonl"],
        "no temp files remain"
    );
}

#[cfg(unix)]
#[test]
fn new_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let e = env("perm");
    write_new(&e.root, &[file("p/a", b"x")]).unwrap();
    let mode = fs::metadata(e.root_dir.join("p/a"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn nothing_is_written_if_any_file_exists() {
    let e = env("exists");
    write(&e.root_dir, "p/old.jsonl", b"keep me");
    let err = write_new(
        &e.root,
        &[
            file("p/fresh.jsonl", b"new"),
            file("p/old.jsonl", b"clobber"),
        ],
    )
    .unwrap_err();
    match err {
        Error::AlreadyExists(v) => assert_eq!(v, vec![PathBuf::from("p/old.jsonl")]),
        other => panic!("{other:?}"),
    }
    assert_eq!(tree(&e.root_dir), ["p/old.jsonl"]);
    assert_eq!(
        fs::read(e.root_dir.join("p/old.jsonl")).unwrap(),
        b"keep me"
    );
}

#[test]
fn a_path_outside_the_root_stops_everything() {
    let e = env("outside");
    for bad in ["../escape", "/abs/escape", "a/../../escape"] {
        let err = write_new(&e.root, &[file("p/ok", b"x"), file(bad, b"y")]).unwrap_err();
        assert!(matches!(err, Error::OutsideRoot(_)), "{bad}: {err:?}");
    }
    assert!(tree(&e.root_dir).is_empty());
    assert!(!e.root_dir.parent().unwrap().join("escape").exists());
}

#[test]
fn duplicate_paths_are_refused() {
    let e = env("dup");
    let err = write_new(&e.root, &[file("a", b"1"), file("./a", b"2")]).unwrap_err();
    assert!(matches!(err, Error::Corrupt(_)), "{err:?}");
    assert!(tree(&e.root_dir).is_empty());
}

#[test]
fn a_failure_part_way_leaves_nothing_behind() {
    let e = env("partial");
    write(&e.root_dir, "blocker", b"a plain file");
    // The second file needs "blocker" to be a directory, so it cannot be written.
    let err = write_new(&e.root, &[file("new/dir/a", b"1"), file("blocker/b", b"2")]);
    assert!(err.is_err());
    assert_eq!(
        tree(&e.root_dir),
        ["blocker"],
        "no temp files, no new files"
    );
    assert!(
        !e.root_dir.join("new").exists(),
        "directories made for the write are removed"
    );
    assert_eq!(
        fs::read(e.root_dir.join("blocker")).unwrap(),
        b"a plain file"
    );
}

#[cfg(unix)]
#[test]
fn a_failure_while_writing_removes_what_was_made_for_the_write() {
    use std::os::unix::fs::PermissionsExt;
    let e = env("partial-write");
    fs::create_dir(e.root_dir.join("ro")).unwrap();
    fs::set_permissions(e.root_dir.join("ro"), fs::Permissions::from_mode(0o555)).unwrap();
    // The first file's directories are made, then the second cannot be created.
    let err = write_new(&e.root, &[file("new/dir/a", b"1"), file("ro/b", b"2")]);
    fs::set_permissions(e.root_dir.join("ro"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(err, Err(Error::Io(_))), "{err:?}");
    assert!(tree(&e.root_dir).is_empty(), "{:?}", tree(&e.root_dir));
    assert!(
        !e.root_dir.join("new").exists(),
        "directories made for the write are removed"
    );
}

#[test]
fn replace_backs_up_before_replacing() {
    let e = env("replace");
    write(&e.root_dir, "p/a.jsonl", b"original");
    let r = replace(
        &e.root,
        &[
            file("p/a.jsonl", b"updated"),
            file("p/b.jsonl", b"brand new"),
        ],
        &e.store,
        meta(Reason::PreForceImport),
    )
    .unwrap();
    assert_eq!(r.replaced, vec![PathBuf::from("p/a.jsonl")]);
    assert_eq!(r.written, vec![PathBuf::from("p/b.jsonl")]);
    assert_eq!(fs::read(e.root_dir.join("p/a.jsonl")).unwrap(), b"updated");
    let id = r.backup.expect("a backup was made");
    let m = e.store.manifest(&id).unwrap();
    assert_eq!(m.reason, Reason::PreForceImport);
    assert_eq!(m.files.len(), 1, "only the existing file is backed up");
    assert_eq!(m.files[0].relative_path, "p/a.jsonl");
    assert!(e.store.verify(&id).unwrap().is_ok());
    // The backup holds the original bytes.
    let back = e.data_dir.join("backups").join(&id.0).join("files/0");
    assert_eq!(fs::read(back).unwrap(), b"original");
    assert_eq!(tree(&e.root_dir), ["p/a.jsonl", "p/b.jsonl"]);
}

#[test]
fn replace_with_nothing_existing_makes_no_backup() {
    let e = env("replace-none");
    let r = replace(
        &e.root,
        &[file("a", b"x")],
        &e.store,
        meta(Reason::PreForceImport),
    )
    .unwrap();
    assert!(r.backup.is_none() && r.replaced.is_empty());
    assert!(e.store.list().unwrap().value.is_empty());
}

#[test]
fn replace_does_nothing_if_the_backup_cannot_be_made() {
    let e = env("replace-nobackup");
    // An existing directory cannot be backed up as a file.
    fs::create_dir_all(e.root_dir.join("p/a")).unwrap();
    write(&e.root_dir, "p/other", b"untouched");
    let err = replace(
        &e.root,
        &[file("p/other", b"changed"), file("p/a", b"x")],
        &e.store,
        meta(Reason::PreForceImport),
    );
    assert!(err.is_err());
    assert_eq!(fs::read(e.root_dir.join("p/other")).unwrap(), b"untouched");
    assert!(
        e.store.list().unwrap().value.is_empty(),
        "no half-made backup is listed"
    );
}
