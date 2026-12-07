mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{TempDir, aism, aism_with_input, copy_dir, fixtures, tree};

const ID1: &str = "11111111-0000-4000-8000-000000000001";
const ID5: &str = "11111111-0000-4000-8000-000000000005";

/// A scratch area: a copy of the fixture projects to write into, a data
/// directory for backups, and a JSON export of one session.
struct World {
    dir: TempDir,
    vars: Vec<(String, String)>,
}

impl World {
    fn new() -> Self {
        let dir = TempDir::new();
        let w = World {
            vars: vec![
                (
                    "AISM_DATA_DIR".into(),
                    dir.path().join("data").display().to_string(),
                ),
                (
                    "AISM_CONFIG_DIR".into(),
                    dir.path().join("config").display().to_string(),
                ),
            ],
            dir,
        };
        fs::create_dir_all(w.claude()).unwrap();
        w
    }

    fn with_fixtures() -> Self {
        let w = World::new();
        copy_dir(&fixtures(), &w.claude());
        w
    }

    fn claude(&self) -> PathBuf {
        self.dir.path().join("claude")
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn vars(&self) -> Vec<(&str, &str)> {
        self.vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }

    fn aism(&self, args: &[&str]) -> common::Out {
        let mut a = vec![
            "--claude-dir",
            self.claude().to_str().unwrap().to_owned().leak(),
        ];
        a.extend_from_slice(args);
        aism(&a, &self.vars())
    }

    fn aism_input(&self, args: &[&str], input: &str, interactive: bool) -> common::Out {
        let mut a = vec![
            "--claude-dir",
            self.claude().to_str().unwrap().to_owned().leak(),
        ];
        a.extend_from_slice(args);
        aism_with_input(&a, &self.vars(), input, interactive)
    }

    /// `aism export --format json` of a fixture session, saved to a file.
    fn json_of(&self, id: &str) -> PathBuf {
        let out = aism(
            &[
                "--claude-dir",
                fixtures().to_str().unwrap(),
                "export",
                id,
                "--format",
                "json",
            ],
            &self.vars(),
        );
        assert_eq!(out.code, 0, "{}", out.stderr);
        let path = self.dir.path().join(format!("{id}.json"));
        fs::write(&path, out.stdout).unwrap();
        path
    }

    fn claude_files(&self) -> Vec<String> {
        tree(&self.claude())
    }
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn new_id(out: &common::Out) -> String {
    out.stdout.trim().to_string()
}

fn hashes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    tree(dir)
        .into_iter()
        .map(|f| {
            let bytes = fs::read(dir.join(&f)).unwrap();
            (f, bytes)
        })
        .collect()
}

// ---- handoff ----

#[test]
fn handoff_is_the_instruction_then_the_record() {
    let out = aism(
        &[
            "--claude-dir",
            s(&fixtures()),
            "export",
            ID1,
            "--format",
            "handoff",
        ],
        &[],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout
            .starts_with("The following is the record of a conversation")
    );
    assert!(out.stdout.contains("Hello fixture"));
    let ja = aism(
        &[
            "--claude-dir",
            s(&fixtures()),
            "--lang",
            "ja",
            "export",
            ID1,
            "--format",
            "handoff",
        ],
        &[],
    );
    assert!(
        ja.stdout
            .starts_with("以下は、別の AI ツールで行った会話の記録です。")
    );
}

#[test]
fn handoff_can_be_limited_in_length() {
    let out = aism(
        &[
            "--claude-dir",
            s(&fixtures()),
            "export",
            ID1,
            "--format",
            "handoff",
            "--max-chars",
            "1",
        ],
        &[],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("within 1 characters"), "{}", out.stdout);
}

#[test]
fn max_chars_only_goes_with_handoff() {
    let out = aism(
        &[
            "--claude-dir",
            s(&fixtures()),
            "export",
            ID1,
            "--max-chars",
            "10",
        ],
        &[],
    );
    assert_eq!(out.code, 2);
    assert!(out.stderr.contains("--max-chars"));
}

// ---- import ----

#[test]
fn importing_json_creates_a_session_claude_code_can_list_and_show() {
    let w = World::new();
    let json = w.json_of(ID1);
    let out = w.aism(&["import", "--from-json", s(&json), "--yes"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let id = new_id(&out);
    assert_eq!(id.len(), 36, "{id:?}");
    assert_eq!(w.claude_files(), [format!("-work-app/{id}.jsonl")]);
    assert!(out.stderr.contains("will create"), "{}", out.stderr);
    assert!(out.stderr.contains("imported as session"), "{}", out.stderr);
    // The plan names the number of messages that will be written.
    let listed = aism(
        &["--claude-dir", s(&fixtures()), "list", "--format", "json"],
        &w.vars(),
    );
    let listed: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
    let count = listed["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == ID1)
        .unwrap()["message_count"]
        .as_u64()
        .unwrap();
    assert!(count > 0);
    assert!(
        out.stderr.contains(&format!("({count} messages)")),
        "{}",
        out.stderr
    );

    let shown = w.aism(&["show", &id]);
    assert_eq!(shown.code, 0, "{}", shown.stderr);
    assert!(shown.stdout.contains("Hello fixture"));
    assert!(shown.stdout.contains("/work/app"));
    let list = w.aism(&["list", "--format", "json"]);
    assert!(list.stdout.contains(&id));
}

#[test]
fn importing_by_id_works_from_any_readable_session() {
    let w = World::with_fixtures();
    let before = w.claude_files().len();
    let out = w.aism(&["import", ID1, "--yes"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let id = new_id(&out);
    assert_ne!(id, ID1);
    assert_eq!(w.claude_files().len(), before + 1);
    assert!(w.aism(&["show", &id]).stdout.contains("Hello fixture"));
}

#[test]
fn importing_the_same_session_twice_stops_the_second_time() {
    let w = World::new();
    let json = w.json_of(ID1);
    let first = w.aism(&["import", "--from-json", s(&json), "--yes"]);
    assert_eq!(first.code, 0);
    let snapshot = hashes(&w.claude());
    let second = w.aism(&["import", "--from-json", s(&json), "--yes"]);
    assert_eq!(second.code, 1);
    assert!(
        second.stderr.contains("already imported"),
        "{}",
        second.stderr
    );
    assert!(second.stderr.contains("--force") && second.stderr.contains("--new-id"));
    assert_eq!(hashes(&w.claude()), snapshot, "nothing changed");
    assert!(second.stdout.is_empty());
}

#[test]
fn new_id_imports_the_session_again_as_another_session() {
    let w = World::new();
    let json = w.json_of(ID1);
    let a = w.aism(&["import", "--from-json", s(&json), "--yes"]);
    let b = w.aism(&["import", "--from-json", s(&json), "--yes", "--new-id"]);
    assert_eq!((a.code, b.code), (0, 0), "{}", b.stderr);
    assert_ne!(new_id(&a), new_id(&b));
    assert_eq!(w.claude_files().len(), 2);
}

#[test]
fn force_backs_up_the_existing_file_and_replaces_it() {
    let w = World::new();
    let json = w.json_of(ID1);
    let first = w.aism(&["import", "--from-json", s(&json), "--yes"]);
    let id = new_id(&first);
    let path = w.claude().join(format!("-work-app/{id}.jsonl"));
    let rendered = fs::read(&path).unwrap();
    fs::write(&path, b"{\"type\":\"user\"}\n").unwrap();

    let out = w.aism(&["import", "--from-json", s(&json), "--yes", "--force"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stderr.contains("will replace"));
    assert!(out.stderr.contains("backed up first"));
    assert_eq!(
        fs::read(&path).unwrap(),
        rendered,
        "the file is rendered again"
    );
    let backups = w.aism(&["backup", "list", "--format", "json"]);
    assert!(
        backups.stdout.contains("pre-force-import"),
        "{}",
        backups.stdout
    );
    // The backup holds what was there before.
    let files: Vec<_> = tree(&w.data().join("backups"))
        .into_iter()
        .filter(|f| f.ends_with("files/0"))
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(
        fs::read(w.data().join("backups").join(&files[0])).unwrap(),
        b"{\"type\":\"user\"}\n"
    );
}

#[test]
fn a_dry_run_shows_the_plan_and_writes_nothing() {
    let w = World::new();
    let json = w.json_of(ID1);
    let out = w.aism(&["import", "--from-json", s(&json), "--dry-run"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stderr.contains("will create") && out.stderr.contains("dry run"));
    assert!(out.stdout.is_empty());
    assert!(w.claude_files().is_empty());
    assert!(!w.data().exists());
    // The plan is shown even when warnings are silenced.
    let quiet = w.aism(&["--quiet", "import", "--from-json", s(&json), "--dry-run"]);
    assert!(quiet.stderr.contains("will create"), "{}", quiet.stderr);
}

#[test]
fn without_yes_and_without_a_person_nothing_is_written() {
    let w = World::new();
    let json = w.json_of(ID1);
    let out = w.aism(&["import", "--from-json", s(&json)]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("--yes"), "{}", out.stderr);
    assert!(w.claude_files().is_empty());
}

#[test]
fn a_person_can_confirm_or_decline() {
    let w = World::new();
    let json = w.json_of(ID1);
    for answer in ["n\n", "\n", "", "maybe\n", "yep\n"] {
        let out = w.aism_input(&["import", "--from-json", s(&json)], answer, true);
        assert_eq!(out.code, 1, "{answer:?}: {}", out.stderr);
        assert!(out.stderr.contains("[y/N]") && out.stderr.contains("nothing was written"));
        assert!(w.claude_files().is_empty(), "{answer:?}");
    }
    let yes = w.aism_input(&["import", "--from-json", s(&json)], "Y\n", true);
    assert_eq!(yes.code, 0, "{}", yes.stderr);
    assert_eq!(w.claude_files().len(), 1);
    let w2 = World::new();
    let full = w2.aism_input(&["import", "--from-json", s(&json)], "YES\n", true);
    assert_eq!(full.code, 0, "{}", full.stderr);
}

#[test]
fn a_session_without_a_working_directory_needs_cwd() {
    let w = World::new();
    let json = w.json_of(ID5);
    let out = w.aism(&["import", "--from-json", s(&json), "--yes"]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(out.stderr.contains("--cwd"));
    assert!(w.claude_files().is_empty());
    let ok = w.aism(&[
        "import",
        "--from-json",
        s(&json),
        "--yes",
        "--cwd",
        "/home/me/proj",
    ]);
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    assert!(
        w.claude_files()[0].starts_with("-home-me-proj/"),
        "{:?}",
        w.claude_files()
    );
}

#[test]
fn cwd_overrides_the_original() {
    let w = World::new();
    let json = w.json_of(ID1);
    let out = w.aism(&[
        "import",
        "--from-json",
        s(&json),
        "--yes",
        "--cwd",
        "/elsewhere",
    ]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(w.claude_files()[0].starts_with("-elsewhere/"));
}

#[test]
fn a_missing_claude_directory_is_an_error_and_nothing_is_created() {
    let w = World::new();
    let json = w.json_of(ID1);
    let missing = w.dir.path().join("no-such-claude");
    let out = aism(
        &[
            "--claude-dir",
            s(&missing),
            "import",
            "--from-json",
            s(&json),
            "--yes",
        ],
        &w.vars(),
    );
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("does not exist"), "{}", out.stderr);
    assert!(!missing.exists());
}

#[test]
fn bad_json_and_unsupported_versions_write_nothing() {
    let w = World::new();
    for (body, expect) in [
        ("not json", "not valid JSON"),
        (
            r#"{"schema_version":2,"session":{"id":"x"}}"#,
            "unsupported schema_version 2",
        ),
        (
            r#"{"schema_version":1,"session":{"id":"x","cwd":"/w"},"messages":[]}"#,
            "no messages",
        ),
    ] {
        let path = w.dir.path().join("bad.json");
        fs::write(&path, body).unwrap();
        let out = w.aism(&["import", "--from-json", s(&path), "--yes"]);
        assert_eq!(out.code, 1, "{body}");
        assert!(out.stderr.contains(expect), "{body}: {}", out.stderr);
    }
    let out = w.aism(&[
        "import",
        "--from-json",
        s(&w.dir.path().join("absent.json")),
        "--yes",
    ]);
    assert_eq!(out.code, 1);
    assert!(w.claude_files().is_empty());
}

#[test]
fn an_id_or_a_json_file_is_required_but_not_both() {
    let w = World::new();
    let json = w.json_of(ID1);
    assert_eq!(w.aism(&["import"]).code, 2);
    assert_eq!(w.aism(&["import", ID1, "--from-json", s(&json)]).code, 2);
}

#[test]
fn import_messages_follow_the_language() {
    let w = World::new();
    let json = w.json_of(ID1);
    let out = w.aism(&[
        "--lang",
        "ja",
        "import",
        "--from-json",
        s(&json),
        "--dry-run",
    ]);
    assert!(
        out.stderr.contains("を作ります") && out.stderr.contains("取り込みます"),
        "{}",
        out.stderr
    );
    let again = w.aism(&["--lang", "ja", "import", "--from-json", s(&json), "--yes"]);
    assert!(again.stderr.contains("取り込みました"), "{}", again.stderr);
    let twice = w.aism(&["--lang", "ja", "import", "--from-json", s(&json), "--yes"]);
    assert!(
        twice.stderr.contains("取り込み済みです"),
        "{}",
        twice.stderr
    );
}

#[test]
fn thinking_and_system_messages_are_reported_not_hidden() {
    let w = World::new();
    let body = r#"{"schema_version":1,"session":{"id":"x","cwd":"/w"},"messages":[
        {"role":"user","timestamp":"2026-01-01T00:00:00.000Z","blocks":[{"type":"text","text":"hi"}]},
        {"role":"assistant","timestamp":"2026-01-01T00:00:01.000Z","blocks":[{"type":"thinking","text":"t"},{"type":"text","text":"yo"}]},
        {"role":"system","blocks":[{"type":"text","text":"sys"}]}]}"#;
    let path = w.dir.path().join("w.json");
    fs::write(&path, body).unwrap();
    let out = w.aism(&["import", "--from-json", s(&path), "--yes"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr.contains("did not write a thinking"),
        "{}",
        out.stderr
    );
    assert!(
        out.stderr.contains("did not write a system-message"),
        "{}",
        out.stderr
    );
    let ja = w.aism(&[
        "--lang",
        "ja",
        "import",
        "--from-json",
        s(&path),
        "--yes",
        "--new-id",
    ]);
    assert!(
        ja.stderr.contains("思考") && ja.stderr.contains("システムメッセージ"),
        "{}",
        ja.stderr
    );
}

#[test]
fn importing_leaves_other_files_alone_and_records_the_import() {
    let w = World::with_fixtures();
    let before = hashes(&w.claude());
    let out = w.aism(&["import", ID1, "--yes"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let after = hashes(&w.claude());
    assert_eq!(after.len(), before.len() + 1);
    for entry in &before {
        assert!(after.contains(entry), "{} changed", entry.0);
    }
    let log = fs::read_to_string(w.data().join("imports.json")).unwrap();
    assert!(log.contains(&new_id(&out)) && log.contains(ID1) && log.contains("\"sha256\""));
}

// ---- backup and restore ----

#[test]
fn a_backup_restores_a_changed_session_byte_for_byte() {
    let w = World::with_fixtures();
    let session = w.claude().join(format!("-synthetic-app/{ID5}.jsonl"));
    let original = fs::read(&session).unwrap();

    let created = w.aism(&["backup", "create", ID5]);
    assert_eq!(created.code, 0, "{}", created.stderr);
    let backup = created.stdout.trim().to_string();
    assert!(backup.ends_with("-11111111"), "{backup}");
    assert!(
        created.stderr.contains("2 files"),
        "the transcript and custom-title.json: {}",
        created.stderr
    );
    assert!(w.aism(&["backup", "verify", &backup]).code == 0);

    fs::write(&session, b"damaged\n").unwrap();
    let refused = w.aism(&["restore", &backup, "--yes"]);
    assert_eq!(refused.code, 1);
    assert!(
        refused.stderr.contains("differs from the backup"),
        "{}",
        refused.stderr
    );
    assert!(
        refused.stderr.contains("already exist or differ"),
        "{}",
        refused.stderr
    );
    assert_eq!(fs::read(&session).unwrap(), b"damaged\n");

    let done = w.aism(&["restore", &backup, "--yes", "--force"]);
    assert_eq!(done.code, 0, "{}", done.stderr);
    assert_eq!(fs::read(&session).unwrap(), original);
    assert!(
        done.stderr.contains("restored 1 files (1 already matched)"),
        "{}",
        done.stderr
    );
    assert!(
        done.stderr.contains("previous state is in backup"),
        "{}",
        done.stderr
    );
    let list = w.aism(&["backup", "list", "--format", "json"]);
    assert!(list.stdout.contains("pre-restore") && list.stdout.contains("manual"));

    let again = w.aism(&["restore", &backup, "--yes"]);
    assert_eq!(again.code, 0);
    assert!(
        again.stderr.contains("nothing to restore"),
        "{}",
        again.stderr
    );
}

#[test]
fn restore_can_be_previewed_and_confirmed() {
    let w = World::with_fixtures();
    let session = w.claude().join(format!("-synthetic-app/{ID5}.jsonl"));
    let backup = w.aism(&["backup", "create", ID5]).stdout.trim().to_string();
    fs::remove_file(&session).unwrap();

    let dry = w.aism(&["restore", &backup, "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", dry.stderr);
    assert!(dry.stderr.contains("will restore") && dry.stderr.contains("dry run"));
    assert!(!session.exists());
    let nobody = w.aism(&["restore", &backup]);
    assert_eq!(nobody.code, 1);
    assert!(nobody.stderr.contains("--yes"));
    assert!(!session.exists());
    let declined = w.aism_input(&["restore", &backup], "n\n", true);
    assert_eq!(declined.code, 1);
    assert!(!session.exists());
    let accepted = w.aism_input(&["restore", &backup], "y\n", true);
    assert_eq!(accepted.code, 0, "{}", accepted.stderr);
    assert!(session.exists());
}

#[test]
fn a_damaged_backup_is_found_and_never_restored() {
    let w = World::with_fixtures();
    let session = w.claude().join(format!("-synthetic-app/{ID5}.jsonl"));
    let backup = w.aism(&["backup", "create", ID5]).stdout.trim().to_string();
    let copy = tree(&w.data().join("backups"))
        .into_iter()
        .find(|f| f.ends_with("files/0"))
        .unwrap();
    let copy = w.data().join("backups").join(copy);
    let mut bytes = fs::read(&copy).unwrap();
    bytes[0] ^= 1;
    fs::write(&copy, bytes).unwrap();
    fs::write(&session, b"current\n").unwrap();

    let verify = w.aism(&["backup", "verify", &backup]);
    assert_eq!(verify.code, 1);
    assert!(
        verify.stderr.contains("problem") && verify.stderr.contains("damaged"),
        "{}",
        verify.stderr
    );
    let restore = w.aism(&["restore", &backup, "--yes", "--force"]);
    assert_eq!(restore.code, 1);
    assert!(restore.stderr.contains("damaged"), "{}", restore.stderr);
    assert_eq!(fs::read(&session).unwrap(), b"current\n");
}

#[test]
fn backup_ids_resolve_by_prefix_and_unknown_ones_are_errors() {
    let w = World::with_fixtures();
    let a = w.aism(&["backup", "create", ID5]).stdout.trim().to_string();
    let b = w.aism(&["backup", "create", ID5]).stdout.trim().to_string();
    assert_ne!(a, b);
    let one = w.aism(&["backup", "verify", &a]);
    assert_eq!(one.code, 0);
    let ambiguous = w.aism(&["backup", "verify", &a[..8]]);
    assert_eq!(ambiguous.code, 1);
    assert!(
        ambiguous.stderr.contains("matches several backups"),
        "{}",
        ambiguous.stderr
    );
    assert!(ambiguous.stderr.contains(&a[..8]));
    let none = w.aism(&["restore", "zzzz", "--yes"]);
    assert_eq!(none.code, 1);
    assert!(none.stderr.contains("no such backup"), "{}", none.stderr);
    assert_eq!(w.aism(&["backup", "create", "no-such-session"]).code, 1);
}

#[test]
fn backup_list_is_a_table_or_json() {
    let w = World::with_fixtures();
    let empty = w.aism(&["backup", "list"]);
    assert_eq!(empty.code, 0);
    assert!(empty.stderr.contains("no backups"));
    let id = w.aism(&["backup", "create", ID5]).stdout.trim().to_string();
    let table = w.aism(&["backup", "list"]);
    assert!(
        table.stdout.contains("BACKUP")
            && table.stdout.contains(&id)
            && table.stdout.contains("manual")
    );
    let ja = w.aism(&["--lang", "ja", "backup", "list"]);
    assert!(
        ja.stdout.contains("バックアップ") && ja.stdout.contains("理由"),
        "{}",
        ja.stdout
    );
    let json: serde_json::Value =
        serde_json::from_str(&w.aism(&["backup", "list", "--format", "json"]).stdout).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["backups"][0]["id"], id.as_str());
    assert_eq!(json["backups"][0]["files"], 2);
    assert_eq!(json["backups"][0]["reason"], "manual");
}

#[test]
fn backup_does_not_change_the_originals() {
    let w = World::with_fixtures();
    let before = hashes(&w.claude());
    w.aism(&["backup", "create", ID5]);
    w.aism(&["backup", "list"]);
    assert_eq!(hashes(&w.claude()), before);
}

#[test]
fn without_a_data_directory_backups_cannot_be_made() {
    let w = World::with_fixtures();
    let out = aism(
        &["--claude-dir", s(&w.claude()), "backup", "create", ID5],
        &[("AISM_CONFIG_DIR", s(&w.dir.path().join("config")))],
    );
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("AISM_DATA_DIR"), "{}", out.stderr);
}
