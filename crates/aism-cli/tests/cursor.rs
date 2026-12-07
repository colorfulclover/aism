//! Cursor in the CLI: the stores are built here from invented conversations
//! (the adapter's own tests cover the formats in detail).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{TempDir, aism, fixtures};
use rusqlite::{Connection, params};
use serde_json::json;

const CLI_ID: &str = "cccccccc-0000-4000-8000-000000000001";
const GUI_ID: &str = "dddddddd-0000-4000-8000-000000000001";

fn field1(id_hex: &str) -> Vec<u8> {
    let mut v = vec![0x0a, 32];
    v.extend((0..32).map(|i| u8::from_str_radix(&id_hex[i * 2..i * 2 + 2], 16).unwrap()));
    v
}

/// `<cli>/chats/aa/<id>/store.db` with one question and one answer.
fn cli_store(cli: &Path, id: &str, question: &str) {
    let dir = cli.join("chats").join("aa").join(id);
    fs::create_dir_all(&dir).unwrap();
    let c = Connection::open(dir.join("store.db")).unwrap();
    c.execute_batch(
        "CREATE TABLE blobs (id TEXT PRIMARY KEY, data BLOB);
         CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);",
    )
    .unwrap();
    let msgs = [
        json!({"role": "user", "content": [{"type": "text", "text": format!("<user_query>{question}</user_query>")}]}),
        json!({"role": "assistant", "content": [{"type": "text", "text": "an answer from the CLI store"}]}),
    ];
    let mut root = Vec::new();
    for (i, m) in msgs.iter().enumerate() {
        let bid = format!("{:064x}", i + 1);
        c.execute(
            "INSERT INTO blobs VALUES (?1, ?2)",
            params![bid, m.to_string().as_bytes()],
        )
        .unwrap();
        root.extend(field1(&bid));
    }
    let rid = format!("{:064x}", 99);
    c.execute("INSERT INTO blobs VALUES (?1, ?2)", params![rid, root])
        .unwrap();
    let meta = json!({"agentId": id, "latestRootBlobId": rid, "name": "A CLI chat",
                      "createdAt": 1_800_000_000_000_i64});
    let hex: String = meta
        .to_string()
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect();
    c.execute("INSERT INTO meta VALUES ('0', ?1)", params![hex])
        .unwrap();
}

/// `<app>/User/globalStorage/state.vscdb` with one composer.
fn gui_store(app: &Path, id: &str, question: &str) {
    let dir = app.join("User").join("globalStorage");
    fs::create_dir_all(&dir).unwrap();
    let c = Connection::open(dir.join("state.vscdb")).unwrap();
    c.execute_batch("CREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);")
        .unwrap();
    let composer = json!({"composerId": id, "createdAt": 1_800_000_900_000_i64, "name": "A GUI chat",
        "fullConversationHeadersOnly": [{"bubbleId": "b1", "type": 1}, {"bubbleId": "b2", "type": 2}]});
    let put = |k: String, v: serde_json::Value| {
        c.execute(
            "INSERT INTO cursorDiskKV VALUES (?1, ?2)",
            params![k, v.to_string().as_bytes()],
        )
        .unwrap();
    };
    put(format!("composerData:{id}"), composer);
    put(
        format!("bubbleId:{id}:b1"),
        json!({"type": 1, "text": question}),
    );
    put(
        format!("bubbleId:{id}:b2"),
        json!({"type": 2, "text": "an answer from the GUI store"}),
    );
}

struct Setup {
    root: TempDir,
}

impl Setup {
    fn new() -> Self {
        let s = Setup {
            root: TempDir::new(),
        };
        cli_store(&s.cli(), CLI_ID, "question for the cli store");
        gui_store(&s.app(), GUI_ID, "question for the gui store");
        s
    }

    fn cli(&self) -> PathBuf {
        self.root.path().join("dot-cursor")
    }

    fn app(&self) -> PathBuf {
        self.root.path().join("app-data")
    }

    fn run(&self, args: &[&str]) -> common::Out {
        let (cli, app) = (self.cli(), self.app());
        let mut v = vec![
            "--cursor-dir",
            cli.to_str().unwrap(),
            "--cursor-app-dir",
            app.to_str().unwrap(),
            "-q",
        ];
        v.extend_from_slice(args);
        aism(&v, &[])
    }
}

fn rows(o: &common::Out) -> Vec<Vec<String>> {
    o.stdout
        .lines()
        .skip(1)
        .map(|l| l.split_whitespace().map(str::to_string).collect())
        .collect()
}

#[test]
fn list_shows_both_cursor_stores_as_one_tool() {
    let s = Setup::new();
    let o = s.run(&["--source", "cursor", "list"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let r = rows(&o);
    assert_eq!(r.len(), 2, "{}", o.stdout);
    assert!(r.iter().all(|r| r[0] == "cursor"));
    assert!(o.stdout.contains("A GUI chat") && o.stdout.contains("A CLI chat"));
}

#[test]
fn cursor_mixes_with_other_tools_and_ids_can_be_qualified() {
    let s = Setup::new();
    let claude = fixtures();
    let o = s.run(&["--claude-dir", claude.to_str().unwrap(), "list"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let sources: std::collections::BTreeSet<_> = rows(&o).iter().map(|r| r[0].clone()).collect();
    assert!(
        sources.contains("cursor") && sources.contains("claude"),
        "{sources:?}"
    );

    let shown = s.run(&["show", &format!("cursor:{}", &GUI_ID[..8])]);
    assert_eq!(shown.code, 0, "{}", shown.stderr);
    assert!(
        shown.stdout.contains("an answer from the GUI store"),
        "{}",
        shown.stdout
    );
}

#[test]
fn export_includes_the_cli_store_conversation() {
    let s = Setup::new();
    let o = s.run(&["--source", "cursor", "export", CLI_ID, "--format", "json"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains("question for the cli store"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("an answer from the CLI store"));
}

#[test]
fn a_machine_without_cursor_leaves_it_out_quietly() {
    let home = TempDir::new();
    home.write(
        ".claude/projects/p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    let h = home.path().to_str().unwrap();
    // XDG_CONFIG_HOME and APPDATA point inside the empty home on every OS.
    let cfg = home.path().join("cfg");
    let c = cfg.to_str().unwrap();
    let o = aism(
        &["list"],
        &[("HOME", h), ("XDG_CONFIG_HOME", c), ("APPDATA", c)],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.stderr, "", "no warning for the missing Cursor data");
    assert!(rows(&o).iter().all(|r| r[0] == "claude"));
}

#[test]
fn asking_for_cursor_without_data_warns() {
    let s = TempDir::new();
    let cli = s.path().join("none-cli");
    let app = s.path().join("none-app");
    let o = aism(
        &[
            "--cursor-dir",
            cli.to_str().unwrap(),
            "--cursor-app-dir",
            app.to_str().unwrap(),
            "list",
        ],
        &[],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stderr.contains(cli.to_str().unwrap()), "{}", o.stderr);
}

#[test]
fn export_never_writes_into_either_cursor_directory() {
    let s = Setup::new();
    for dir in [s.cli(), s.app()] {
        let target = dir.join("out.md");
        let o = s.run(&[
            "--source",
            "cursor",
            "export",
            CLI_ID,
            "-o",
            target.to_str().unwrap(),
            "--force",
        ]);
        assert_eq!(o.code, 1, "{}", o.stderr);
        assert!(o.stderr.contains("source directory"), "{}", o.stderr);
        assert!(!target.exists());
    }
}

#[test]
fn cursor_data_is_not_changed_by_listing_and_exporting() {
    let s = Setup::new();
    let snap = |p: &Path| {
        let mut all = Vec::new();
        let mut stack = vec![p.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).unwrap().filter_map(|e| e.ok()) {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let m = fs::metadata(&path).unwrap();
                    all.push((
                        path.clone(),
                        fs::read(&path).unwrap(),
                        m.modified().unwrap(),
                    ));
                }
            }
        }
        all.sort();
        all
    };
    let before = (snap(&s.cli()), snap(&s.app()));
    s.run(&["list"]);
    s.run(&["export", CLI_ID, "--format", "json"]);
    s.run(&["export", GUI_ID, "--format", "json"]);
    assert!(before == (snap(&s.cli()), snap(&s.app())));
}

#[test]
fn search_finds_cursor_text() {
    let s = Setup::new();
    let data = TempDir::new();
    let d = data.path().join("data");
    let (cli, app) = (s.cli(), s.app());
    let run = |args: &[&str]| {
        let mut v = vec![
            "--cursor-dir",
            cli.to_str().unwrap(),
            "--cursor-app-dir",
            app.to_str().unwrap(),
            "-q",
        ];
        v.extend_from_slice(args);
        aism(&v, &[("AISM_DATA_DIR", d.to_str().unwrap())])
    };
    let o = run(&["search", "question", "--source", "cursor"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let r = rows(&o);
    assert_eq!(r.len(), 2, "{}", o.stdout);
    assert!(r.iter().all(|r| r[0] == "cursor"));
    let one = run(&["search", "gui", "--source", "cursor"]);
    // The word is in both messages of the GUI conversation, and only there.
    let hits = rows(&one);
    assert_eq!(hits.len(), 2, "{}", one.stdout);
    assert!(hits.iter().all(|r| r[1] == GUI_ID[..8]), "{}", one.stdout);
}
