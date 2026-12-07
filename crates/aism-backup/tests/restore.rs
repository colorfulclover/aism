mod common;
use common::*;

use std::fs;
use std::path::PathBuf;

use aism_backup::{Error, Reason, RestoreOptions, Root};

fn paths(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

const FORCE: RestoreOptions = RestoreOptions {
    force: true,
    dry_run: false,
};
const PLAIN: RestoreOptions = RestoreOptions {
    force: false,
    dry_run: false,
};

#[test]
fn a_restore_brings_back_the_exact_bytes() {
    let e = env("roundtrip");
    let original: Vec<u8> = (0..100_000u32).map(|i| (i % 253) as u8).collect();
    write(&e.root_dir, "p/a.jsonl", &original);
    let id = e
        .store
        .create(&e.root, &paths(&["p/a.jsonl"]), meta(Reason::Manual))
        .unwrap();
    write(&e.root_dir, "p/a.jsonl", b"damaged by something");
    let r = e.store.restore(&id, &e.root, FORCE).unwrap();
    assert_eq!(r.restored, paths(&["p/a.jsonl"]));
    assert_eq!(fs::read(e.root_dir.join("p/a.jsonl")).unwrap(), original);
}

#[test]
fn different_content_stops_the_restore_without_force() {
    let e = env("conflict");
    write(&e.root_dir, "a", b"original");
    let id = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    write(&e.root_dir, "a", b"newer work");
    match e.store.restore(&id, &e.root, PLAIN) {
        Err(Error::AlreadyExists(v)) => assert_eq!(v, paths(&["a"])),
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(e.root_dir.join("a")).unwrap(), b"newer work");
    assert_eq!(
        e.store.list().unwrap().value.len(),
        1,
        "no pre-restore backup either"
    );
}

#[test]
fn force_backs_up_the_current_state_first() {
    let e = env("pre-restore");
    write(&e.root_dir, "a", b"original");
    let id = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    write(&e.root_dir, "a", b"newer work");
    let r = e.store.restore(&id, &e.root, FORCE).unwrap();
    let pre = r.pre_restore_backup.expect("current state was backed up");
    assert_eq!(e.store.manifest(&pre).unwrap().reason, Reason::PreRestore);
    let saved = e.data_dir.join("backups").join(&pre.0).join("files/0");
    assert_eq!(fs::read(saved).unwrap(), b"newer work");
    assert_eq!(fs::read(e.root_dir.join("a")).unwrap(), b"original");
}

#[test]
fn matching_files_are_left_alone_and_nothing_is_backed_up() {
    let e = env("unchanged");
    write(&e.root_dir, "same", b"s");
    write(&e.root_dir, "gone", b"g");
    let id = e
        .store
        .create(&e.root, &paths(&["same", "gone"]), meta(Reason::Manual))
        .unwrap();
    fs::remove_file(e.root_dir.join("gone")).unwrap();
    let r = e.store.restore(&id, &e.root, PLAIN).unwrap();
    assert_eq!(r.unchanged, paths(&["same"]));
    assert_eq!(r.restored, paths(&["gone"]));
    assert!(r.conflicts.is_empty() && r.pre_restore_backup.is_none());
    assert_eq!(e.store.list().unwrap().value.len(), 1);
}

#[test]
fn missing_directories_are_recreated_and_modes_come_back() {
    let e = env("recreate");
    write(&e.root_dir, "deep/er/a", b"x");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            e.root_dir.join("deep/er/a"),
            fs::Permissions::from_mode(0o640),
        )
        .unwrap();
    }
    let id = e
        .store
        .create(&e.root, &paths(&["deep/er/a"]), meta(Reason::Manual))
        .unwrap();
    fs::remove_dir_all(e.root_dir.join("deep")).unwrap();
    e.store.restore(&id, &e.root, PLAIN).unwrap();
    assert_eq!(fs::read(e.root_dir.join("deep/er/a")).unwrap(), b"x");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(e.root_dir.join("deep/er/a"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o640);
    }
}

#[test]
fn a_damaged_copy_stops_the_restore_before_anything_is_written() {
    let e = env("damaged");
    write(&e.root_dir, "a", b"first");
    write(&e.root_dir, "b", b"second");
    let id = e
        .store
        .create(&e.root, &paths(&["a", "b"]), meta(Reason::Manual))
        .unwrap();
    fs::remove_file(e.root_dir.join("a")).unwrap();
    write(&e.root_dir, "b", b"current");
    // One byte of the second copy changes.
    fs::write(
        e.data_dir.join("backups").join(&id.0).join("files/1"),
        b"seconD",
    )
    .unwrap();
    let err = e.store.restore(&id, &e.root, FORCE).unwrap_err();
    assert!(matches!(err, Error::Corrupt(_)), "{err:?}");
    assert!(
        !e.root_dir.join("a").exists(),
        "the intact copy was not restored either"
    );
    assert_eq!(fs::read(e.root_dir.join("b")).unwrap(), b"current");
}

#[test]
fn a_dry_run_writes_nothing() {
    let e = env("dry");
    write(&e.root_dir, "a", b"orig");
    write(&e.root_dir, "b", b"orig-b");
    let id = e
        .store
        .create(&e.root, &paths(&["a", "b"]), meta(Reason::Manual))
        .unwrap();
    fs::remove_file(e.root_dir.join("a")).unwrap();
    write(&e.root_dir, "b", b"changed");
    let opts = RestoreOptions {
        force: false,
        dry_run: true,
    };
    let r = e.store.restore(&id, &e.root, opts).unwrap();
    assert_eq!(r.conflicts, paths(&["b"]));
    assert_eq!(r.restored, paths(&["a", "b"]));
    assert!(!e.root_dir.join("a").exists());
    assert_eq!(fs::read(e.root_dir.join("b")).unwrap(), b"changed");
    assert_eq!(e.store.list().unwrap().value.len(), 1);
}

#[test]
fn a_backup_restores_into_another_root() {
    let e = env("other-root");
    write(&e.root_dir, "p/a", b"portable");
    let id = e
        .store
        .create(&e.root, &paths(&["p/a"]), meta(Reason::Manual))
        .unwrap();
    let other = e.root_dir.parent().unwrap().join("elsewhere");
    fs::create_dir_all(&other).unwrap();
    let other_root = Root::new(&other).unwrap();
    e.store.restore(&id, &other_root, PLAIN).unwrap();
    assert_eq!(fs::read(other.join("p/a")).unwrap(), b"portable");
}

#[test]
fn a_manifest_that_points_outside_the_root_writes_nothing() {
    let e = env("traversal");
    write(&e.root_dir, "a", b"x");
    let id = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    let mpath = e.data_dir.join("backups").join(&id.0).join("manifest.json");
    let text = fs::read_to_string(&mpath)
        .unwrap()
        .replace("\"a\"", "\"../escaped\"");
    fs::write(&mpath, text).unwrap();
    let err = e.store.restore(&id, &e.root, FORCE).unwrap_err();
    assert!(matches!(err, Error::OutsideRoot(_)), "{err:?}");
    assert!(!e.root_dir.parent().unwrap().join("escaped").exists());
}

#[test]
fn an_unknown_backup_or_future_manifest_is_refused() {
    let e = env("unknown");
    write(&e.root_dir, "a", b"x");
    let missing = aism_backup::BackupId("nope".into());
    assert!(matches!(
        e.store.restore(&missing, &e.root, PLAIN),
        Err(Error::NoSuchBackup(_))
    ));
    let id = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    let mpath = e.data_dir.join("backups").join(&id.0).join("manifest.json");
    let text = fs::read_to_string(&mpath)
        .unwrap()
        .replace("\"schema_version\": 1", "\"schema_version\": 5");
    fs::write(&mpath, text).unwrap();
    fs::remove_file(e.root_dir.join("a")).unwrap();
    assert!(matches!(
        e.store.restore(&id, &e.root, FORCE),
        Err(Error::UnsupportedVersion(5))
    ));
    assert!(!e.root_dir.join("a").exists());
}
