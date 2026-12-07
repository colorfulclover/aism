mod common;
use common::*;

use std::fs;
use std::path::PathBuf;

use aism_backup::{Error, ImportEntry, ImportedFile, Reason};

fn paths(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

#[test]
fn a_backup_copies_bytes_exactly_and_describes_them() {
    let e = env("create");
    // Larger than one copy chunk, with bytes that are not valid UTF-8.
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    write(&e.root_dir, "p/a.jsonl", &big);
    write(
        &e.root_dir,
        "p/a/custom-title.json",
        br#"{"customTitle":"t"}"#,
    );
    let id = e
        .store
        .create(
            &e.root,
            &paths(&["p/a.jsonl", "p/a/custom-title.json"]),
            meta(Reason::Manual),
        )
        .unwrap();
    assert!(id.0.ends_with("-1a2b3c4d"), "{id}");
    let m = e.store.manifest(&id).unwrap();
    assert_eq!((m.schema_version, m.reason), (1, Reason::Manual));
    assert_eq!(
        (m.source.as_str(), m.root_kind.as_str()),
        ("claude", "claude-projects")
    );
    assert_eq!(m.backup_id, id.0);
    assert_eq!(m.files.len(), 2);
    assert_eq!(m.files[0].relative_path, "p/a.jsonl");
    assert_eq!(m.files[0].size, big.len() as u64);
    assert_eq!(m.files[1].relative_path, "p/a/custom-title.json");
    let dir = e.data_dir.join("backups").join(&id.0);
    assert_eq!(fs::read(dir.join("files/0")).unwrap(), big);
    assert!(e.store.verify(&id).unwrap().is_ok());
    // The manifest records no absolute path.
    let text = fs::read_to_string(dir.join("manifest.json")).unwrap();
    assert!(!text.contains(e.root_dir.to_str().unwrap()));
}

#[cfg(unix)]
#[test]
fn backups_are_private_and_keep_the_recorded_mode() {
    use std::os::unix::fs::PermissionsExt;
    let e = env("perm");
    write(&e.root_dir, "a", b"x");
    fs::set_permissions(e.root_dir.join("a"), fs::Permissions::from_mode(0o640)).unwrap();
    let id = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    let dir = e.data_dir.join("backups").join(&id.0);
    let mode = |p: PathBuf| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(e.data_dir.join("backups")), 0o700);
    assert_eq!(mode(dir.clone()), 0o700);
    assert_eq!(mode(dir.join("files/0")), 0o600);
    assert_eq!(mode(dir.join("manifest.json")), 0o600);
    assert_eq!(e.store.manifest(&id).unwrap().files[0].mode, Some(0o640));
}

#[test]
fn creating_a_backup_does_not_touch_the_original() {
    let e = env("untouched");
    write(&e.root_dir, "a", b"data");
    let before = fs::metadata(e.root_dir.join("a"))
        .unwrap()
        .modified()
        .unwrap();
    e.store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    e.store.list().unwrap();
    assert_eq!(fs::read(e.root_dir.join("a")).unwrap(), b"data");
    assert_eq!(
        fs::metadata(e.root_dir.join("a"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

#[test]
fn a_missing_file_or_bad_path_makes_no_backup() {
    let e = env("missing");
    write(&e.root_dir, "a", b"x");
    let err = e
        .store
        .create(&e.root, &paths(&["a", "nope"]), meta(Reason::Manual));
    assert!(matches!(err, Err(Error::NotFound(_))));
    let err = e
        .store
        .create(&e.root, &paths(&["a", "../x"]), meta(Reason::Manual));
    assert!(matches!(err, Err(Error::OutsideRoot(_))));
    assert!(e.store.list().unwrap().value.is_empty());
    let backups = e.data_dir.join("backups");
    assert!(!backups.exists() || fs::read_dir(backups).unwrap().next().is_none());
}

#[test]
fn two_backups_in_the_same_second_get_different_ids() {
    let e = env("ids");
    write(&e.root_dir, "a", b"x");
    let ids: Vec<_> = (0..5)
        .map(|_| {
            e.store
                .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
                .unwrap()
        })
        .collect();
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 5);
    assert_eq!(e.store.list().unwrap().value.len(), 5);
}

#[test]
fn list_shows_size_and_reason_and_skips_damaged_backups_with_a_warning() {
    let e = env("list");
    write(&e.root_dir, "a", b"12345");
    write(&e.root_dir, "b", b"123");
    let one = e
        .store
        .create(&e.root, &paths(&["a", "b"]), meta(Reason::Manual))
        .unwrap();
    let listing = e.store.list().unwrap();
    assert!(listing.warnings.is_empty());
    let s = &listing.value[0];
    assert_eq!(
        (s.id.clone(), s.files, s.size, s.reason),
        (one.clone(), 2, 8, Reason::Manual)
    );
    assert_eq!(
        (s.source.as_str(), s.session_id.as_str()),
        ("claude", "1a2b3c4d-5e6f")
    );
    // A backup whose manifest is from the future is skipped, not fatal.
    let bad = e.data_dir.join("backups/20300101T000000Z-bad");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("manifest.json"), r#"{"schema_version":2}"#).unwrap();
    let listing = e.store.list().unwrap();
    assert_eq!(listing.value.len(), 1);
    assert_eq!(listing.warnings.len(), 1);
    assert_eq!(
        listing.warnings[0].location.as_deref(),
        Some("20300101T000000Z-bad")
    );
    assert!(matches!(
        e.store
            .manifest(&aism_backup::BackupId("20300101T000000Z-bad".into())),
        Err(Error::UnsupportedVersion(2))
    ));
}

#[test]
fn list_is_newest_first_and_ignores_unfinished_backups() {
    let e = env("order");
    write(&e.root_dir, "a", b"x");
    let first = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    let second = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::PreRestore))
        .unwrap();
    fs::create_dir_all(e.data_dir.join("backups/20990101T000000Z-x.partial")).unwrap();
    let listing = e.store.list().unwrap();
    assert!(
        listing.warnings.is_empty(),
        "an unfinished backup is not even mentioned"
    );
    let ids: Vec<_> = listing.value.into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![second, first]);
}

#[test]
fn ids_resolve_by_exact_name_or_unique_prefix() {
    let e = env("resolve");
    write(&e.root_dir, "a", b"x");
    let id = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    assert_eq!(e.store.resolve(&id.0).unwrap(), id);
    assert_eq!(e.store.resolve(&id.0[..12]).unwrap(), id);
    assert!(matches!(
        e.store.resolve("zzz"),
        Err(Error::NoSuchBackup(_))
    ));
    assert!(matches!(e.store.resolve(""), Err(Error::NoSuchBackup(_))));
    let id2 = e
        .store
        .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
        .unwrap();
    match e.store.resolve(&id.0[..8]) {
        Err(Error::Ambiguous(c)) => assert!(c.contains(&id.0) && c.contains(&id2.0)),
        other => panic!("{other:?}"),
    }
    // An exact id wins even when it is also a prefix of another.
    assert_eq!(e.store.resolve(&id.0).unwrap(), id);
}

#[test]
fn ambiguous_ids_list_at_most_five_candidates() {
    let e = env("ambiguous5");
    write(&e.root_dir, "a", b"x");
    for _ in 0..7 {
        e.store
            .create(&e.root, &paths(&["a"]), meta(Reason::Manual))
            .unwrap();
    }
    match e.store.resolve("2") {
        Err(Error::Ambiguous(c)) => assert_eq!(c.len(), 5),
        other => panic!("{other:?}"),
    }
}

#[test]
fn verify_finds_changed_resized_and_missing_copies() {
    let e = env("verify");
    write(&e.root_dir, "a", b"hello");
    write(&e.root_dir, "b", b"world");
    write(&e.root_dir, "c", b"third");
    let id = e
        .store
        .create(&e.root, &paths(&["a", "b", "c"]), meta(Reason::Manual))
        .unwrap();
    let files = e.data_dir.join("backups").join(&id.0).join("files");
    fs::write(files.join("0"), b"hellO").unwrap(); // same size, one byte changed
    fs::write(files.join("1"), b"worl").unwrap(); // shorter
    fs::remove_file(files.join("2")).unwrap(); // missing
    let r = e.store.verify(&id).unwrap();
    assert_eq!(r.checked, 3);
    assert_eq!(r.problems.len(), 3, "{:?}", r.problems);
    assert!(!r.is_ok());
}

#[test]
fn import_records_accumulate_and_refuse_a_future_version() {
    let e = env("imports");
    assert!(e.store.imports().unwrap().is_empty());
    let entry = |id: &str| ImportEntry {
        imported_at: "2026-12-07T00:00:00.000Z".into(),
        from_source: "cursor".into(),
        from_id: "x".into(),
        to_tool: "claude".into(),
        to_id: id.into(),
        files: vec![ImportedFile {
            relative_path: "p/a.jsonl".into(),
            sha256: "00".into(),
        }],
    };
    e.store.record_import(entry("one")).unwrap();
    e.store.record_import(entry("two")).unwrap();
    let all = e.store.imports().unwrap();
    assert_eq!(
        all.iter().map(|i| i.to_id.as_str()).collect::<Vec<_>>(),
        ["one", "two"]
    );
    assert!(
        tree(&e.data_dir).iter().all(|f| !f.contains(".aism-tmp")),
        "{:?}",
        tree(&e.data_dir)
    );
    fs::write(
        e.data_dir.join("imports.json"),
        r#"{"schema_version":9,"imports":[]}"#,
    )
    .unwrap();
    assert!(matches!(
        e.store.imports(),
        Err(Error::UnsupportedVersion(9))
    ));
    assert!(e.store.record_import(entry("three")).is_err());
    assert_eq!(
        fs::read_to_string(e.data_dir.join("imports.json")).unwrap(),
        r#"{"schema_version":9,"imports":[]}"#,
        "a file from the future is never overwritten"
    );
}
