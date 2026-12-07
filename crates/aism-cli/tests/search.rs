mod common;

use std::fs;

use common::{TempDir, ag_fixtures, aism, fixtures};

const ROW_JA: &[u8] = "{\"type\":\"user\",\"uuid\":\"u\",\"timestamp\":\"2026-03-01T00:00:00Z\",\"message\":{\"content\":\"日本語の全文検索を試します\"}}\n".as_bytes();

struct Env {
    data: TempDir,
    claude: String,
    ag: String,
}

impl Env {
    fn new() -> Self {
        Env {
            data: TempDir::new(),
            claude: fixtures().to_str().unwrap().to_string(),
            ag: ag_fixtures().to_str().unwrap().to_string(),
        }
    }

    fn data_dir(&self) -> String {
        self.data.path().join("data").to_str().unwrap().to_string()
    }

    fn index_file(&self) -> std::path::PathBuf {
        self.data.path().join("data").join("index.db")
    }

    /// Runs with both fixture directories and the temporary data directory.
    fn run(&self, args: &[&str]) -> common::Out {
        let d = self.data_dir();
        let mut v = vec![
            "--claude-dir",
            self.claude.as_str(),
            "--antigravity-dir",
            self.ag.as_str(),
        ];
        v.extend_from_slice(args);
        aism(&v, &[("AISM_DATA_DIR", d.as_str())])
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
fn search_finds_text_in_all_tools() {
    let e = Env::new();
    let o = e.run(&["-q", "search", "fixture"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let header: Vec<_> = o
        .stdout
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(&header[..4], ["SOURCE", "ID", "TIME", "(UTC)"]);
    let sources: Vec<_> = rows(&o).iter().map(|r| r[0].clone()).collect();
    assert!(
        sources.contains(&"claude".to_string()) && sources.contains(&"antigravity".to_string()),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("Hello fixture"), "{}", o.stdout);
}

#[test]
fn the_json_output_has_the_documented_fields() {
    let e = Env::new();
    let o = e.run(&["-q", "search", "fixture", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["schema_version"], 1);
    let hits = v["hits"].as_array().unwrap();
    assert!(!hits.is_empty());
    for h in hits {
        for key in ["source", "id", "title", "index", "role", "at", "snippet"] {
            assert!(h.get(key).is_some(), "missing {key}: {h}");
        }
        assert!(["user", "assistant"].contains(&h["role"].as_str().unwrap()));
        assert!(h["index"].is_number());
    }
    let ag = hits.iter().find(|h| h["source"] == "antigravity").unwrap();
    assert_eq!(ag["title"], "Fixture Title");
    assert_eq!(ag["role"], "user");
    assert_eq!(ag["index"], 0);
    assert_eq!(ag["at"], "2026-02-01T00:00:00.000Z");
}

#[test]
fn every_word_must_be_in_the_same_message() {
    let e = Env::new();
    let both = e.run(&["-q", "search", "Hello", "second", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&both.stdout).unwrap();
    assert_eq!(
        v["hits"].as_array().unwrap().len(),
        1,
        "only the Antigravity message has both words"
    );
    assert_eq!(v["hits"][0]["source"], "antigravity");
    let none = e.run(&["-q", "search", "Hello", "Greeting"]);
    assert_eq!(rows(&none).len(), 0);
}

#[test]
fn japanese_text_is_found_with_two_and_three_characters() {
    let e = Env::new();
    let claude = TempDir::new();
    claude.write("p/ja.jsonl", ROW_JA);
    let c = claude.path().to_str().unwrap();
    let d = e.data_dir();
    let run = |term: &str| {
        aism(
            &["--claude-dir", c, "-q", "search", term, "--format", "json"],
            &[("AISM_DATA_DIR", d.as_str())],
        )
    };
    for term in ["全文検索", "全文検", "検索", "索", "日本語の"] {
        let v: serde_json::Value = serde_json::from_str(&run(term).stdout).unwrap();
        assert_eq!(v["hits"].as_array().unwrap().len(), 1, "{term}");
    }
    let v: serde_json::Value = serde_json::from_str(&run("存在しない語").stdout).unwrap();
    assert!(v["hits"].as_array().unwrap().is_empty());
}

#[test]
fn source_and_limit_options() {
    let e = Env::new();
    assert_eq!(e.run(&["-q", "index"]).code, 0, "index both tools first");
    let ag = e.run(&[
        "-q",
        "search",
        "fixture",
        "--source",
        "antigravity",
        "--no-update",
    ]);
    assert!(
        rows(&ag).iter().all(|r| r[0] == "antigravity"),
        "{}",
        ag.stdout
    );
    assert!(!rows(&ag).is_empty());
    let one = e.run(&["-q", "search", "fixture", "--limit", "1"]);
    assert_eq!(rows(&one).len(), 1);
    let zero = e.run(&["-q", "search", "fixture", "--limit", "0"]);
    assert_eq!(rows(&zero).len(), 0);
    let bad = e.run(&["search", "fixture", "--source", "cursor"]);
    assert_eq!(bad.code, 2);
}

#[test]
fn only_user_and_assistant_text_can_be_found() {
    let e = Env::new();
    for hidden in [
        "plan the work",
        "file body",
        "a.txt b.txt",
        "Subagent answer",
    ] {
        let o = e.run(&["-q", "search", hidden]);
        assert_eq!(
            rows(&o).len(),
            0,
            "{hidden} must not be searchable: {}",
            o.stdout
        );
    }
    assert_eq!(
        rows(&e.run(&["-q", "search", "Looking"])).len(),
        1,
        "assistant text is searchable"
    );
}

#[test]
fn the_index_is_created_on_first_use_and_reported() {
    let e = Env::new();
    assert!(!e.index_file().exists());
    let o = e.run(&["search", "fixture"]);
    assert!(e.index_file().is_file());
    assert!(o.stderr.contains("claude: 7 added"), "{}", o.stderr);
    assert!(o.stderr.contains("antigravity: 3 added"), "{}", o.stderr);
    let again = e.run(&["search", "fixture"]);
    assert!(
        again
            .stderr
            .contains("claude: 0 added, 0 updated, 0 removed, 7 unchanged"),
        "{}",
        again.stderr
    );
    let quiet = e.run(&["-q", "search", "fixture"]);
    assert_eq!(quiet.stderr, "");
}

#[cfg(unix)]
#[test]
fn the_index_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::new();
    e.run(&["-q", "search", "fixture"]);
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&e.index_file()), 0o600);
    assert_eq!(mode(e.index_file().parent().unwrap()), 0o700);
}

#[test]
fn no_update_searches_the_index_as_it_is() {
    let e = Env::new();
    let empty = e.run(&["search", "fixture", "--no-update"]);
    assert_eq!(empty.code, 0, "{}", empty.stderr);
    assert!(empty.stderr.contains("index is empty"), "{}", empty.stderr);
    assert_eq!(rows(&empty).len(), 0);

    assert_eq!(e.run(&["-q", "index"]).code, 0);
    let after = e.run(&["-q", "search", "fixture", "--no-update"]);
    assert!(!rows(&after).is_empty());
    let miss = e.run(&["search", "zzzz-nothing", "--no-update"]);
    assert!(miss.stderr.contains("no matches"), "{}", miss.stderr);
    assert!(!miss.stderr.contains("index is empty"));
}

#[test]
fn search_sees_new_sessions_and_forgets_removed_ones() {
    let e = Env::new();
    let claude = TempDir::new();
    let first = claude.write("p/a.jsonl", b"{\"type\":\"user\",\"uuid\":\"u\",\"timestamp\":\"2026-03-01T00:00:00Z\",\"message\":{\"content\":\"alpha topic\"}}\n");
    let c = claude.path().to_str().unwrap();
    let d = e.data_dir();
    let run = |args: &[&str]| {
        let mut v = vec!["--claude-dir", c, "-q"];
        v.extend_from_slice(args);
        aism(&v, &[("AISM_DATA_DIR", d.as_str())])
    };
    assert_eq!(rows(&run(&["search", "alpha"])).len(), 1);

    claude.write("p/b.jsonl", b"{\"type\":\"user\",\"uuid\":\"u\",\"timestamp\":\"2026-03-02T00:00:00Z\",\"message\":{\"content\":\"beta topic\"}}\n");
    assert_eq!(
        rows(&run(&["search", "beta", "--no-update"])).len(),
        0,
        "not updated yet"
    );
    assert_eq!(
        rows(&run(&["search", "beta"])).len(),
        1,
        "search updates first"
    );

    fs::remove_file(first).unwrap();
    assert_eq!(
        rows(&run(&["search", "alpha"])).len(),
        0,
        "a removed session leaves the index"
    );
    assert_eq!(rows(&run(&["search", "topic"])).len(), 1);
}

#[test]
fn a_tool_that_is_not_available_keeps_its_rows() {
    let e = Env::new();
    e.run(&["-q", "index"]);
    // Now only Claude Code can be found; Antigravity has no known directory.
    let d = e.data_dir();
    let o = aism(
        &[
            "--claude-dir",
            &e.claude,
            "-q",
            "search",
            "fixture",
            "--format",
            "json",
        ],
        &[("AISM_DATA_DIR", d.as_str())],
    );
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    let sources: std::collections::BTreeSet<_> = v["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["source"].as_str().unwrap().to_string())
        .collect();
    assert!(
        sources.contains("antigravity"),
        "its rows were not removed: {sources:?}"
    );
    // Narrowing with --source does not drop the other tool either.
    let narrow = aism(
        &[
            "--claude-dir",
            &e.claude,
            "--source",
            "claude",
            "-q",
            "index",
        ],
        &[("AISM_DATA_DIR", d.as_str())],
    );
    assert_eq!(narrow.code, 0);
    let again = e.run(&["-q", "search", "fixture", "--source", "antigravity"]);
    assert!(!rows(&again).is_empty());
}

#[cfg(unix)]
#[test]
fn a_tool_that_cannot_be_listed_keeps_its_rows_and_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::new();
    let claude = TempDir::new();
    claude.write("p/a.jsonl", b"{\"type\":\"user\",\"uuid\":\"u\",\"timestamp\":\"2026-03-01T00:00:00Z\",\"message\":{\"content\":\"kept words\"}}\n");
    let c = claude.path().to_str().unwrap().to_string();
    let d = e.data_dir();
    let run = |extra: &[&str]| {
        let mut v = vec!["--claude-dir", c.as_str()];
        v.extend_from_slice(extra);
        aism(&v, &[("AISM_DATA_DIR", d.as_str())])
    };
    assert_eq!(run(&["-q", "index"]).code, 0);
    fs::set_permissions(claude.path(), fs::Permissions::from_mode(0o000)).unwrap();
    let blocked = fs::read_dir(claude.path()).is_err();
    let idx = run(&["index"]);
    let search = run(&["search", "kept"]);
    fs::set_permissions(claude.path(), fs::Permissions::from_mode(0o755)).unwrap();
    if !blocked {
        return; // running with rights that ignore permissions
    }
    assert_eq!(
        idx.code, 1,
        "index reports the tool that could not be listed: {}",
        idx.stderr
    );
    assert!(idx.stderr.contains("error: "), "{}", idx.stderr);
    assert_eq!(
        search.code, 0,
        "search still works with the old rows: {}",
        search.stderr
    );
    assert!(
        search.stderr.contains("error: "),
        "the failure is still reported"
    );
    assert_eq!(rows(&search).len(), 1, "{}", search.stdout);
}

#[test]
fn progress_is_reported_every_ten_sessions() {
    let e = Env::new();
    let claude = TempDir::new();
    for i in 0..25 {
        claude.write(
            &format!("p/s{i:02}.jsonl"),
            format!(
                "{{\"type\":\"user\",\"uuid\":\"u\",\"message\":{{\"content\":\"text {i}\"}}}}\n"
            )
            .as_bytes(),
        );
    }
    let c = claude.path().to_str().unwrap();
    let d = e.data_dir();
    let o = aism(
        &["--claude-dir", c, "index"],
        &[("AISM_DATA_DIR", d.as_str())],
    );
    assert!(o.stderr.contains("read 10 of 25"), "{}", o.stderr);
    assert!(o.stderr.contains("read 20 of 25"), "{}", o.stderr);
    assert!(
        !o.stderr.contains("read 25 of 25") && !o.stderr.contains("read 5 of"),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains("claude: 25 added"), "{}", o.stderr);
    let ja = aism(
        &["--lang", "ja", "--claude-dir", c, "index", "--rebuild"],
        &[("AISM_DATA_DIR", d.as_str())],
    );
    assert!(
        ja.stderr.contains("25 件中 10 件を読みました"),
        "{}",
        ja.stderr
    );
}

#[test]
fn an_index_of_an_old_version_is_rebuilt_in_both_languages() {
    let e = Env::new();
    e.run(&["-q", "index"]);
    let patch = || {
        let mut bytes = fs::read(e.index_file()).unwrap();
        bytes[60..64].copy_from_slice(&99u32.to_be_bytes());
        fs::write(e.index_file(), bytes).unwrap();
    };
    patch();
    let en = e.run(&["search", "fixture"]);
    assert!(
        en.stderr.contains("search index was rebuilt (version)"),
        "{}",
        en.stderr
    );
    patch();
    let ja = e.run(&["--lang", "ja", "search", "fixture"]);
    assert!(
        ja.stderr
            .contains("検索の索引を作り直しました (索引の形式が古い)"),
        "{}",
        ja.stderr
    );
}

#[test]
fn index_clear_and_rebuild() {
    let e = Env::new();
    e.run(&["-q", "index"]);
    assert!(e.index_file().is_file());
    let clear = e.run(&["index", "--clear"]);
    assert_eq!(clear.code, 0, "{}", clear.stderr);
    assert!(
        clear.stderr.contains("deleted the search index"),
        "{}",
        clear.stderr
    );
    assert!(!e.index_file().exists());
    assert_eq!(
        e.run(&["-q", "index", "--clear"]).code,
        0,
        "clearing nothing is fine"
    );

    e.run(&["-q", "index"]);
    let rebuilt = e.run(&["index", "--rebuild"]);
    assert!(
        rebuilt.stderr.contains("claude: 7 added"),
        "everything is read again: {}",
        rebuilt.stderr
    );
    assert_eq!(
        e.run(&["index", "--rebuild", "--clear"]).code,
        2,
        "the options exclude each other"
    );
}

#[test]
fn clear_works_without_any_tool_directory() {
    let data = TempDir::new();
    let d = data.path().join("data");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("index.db"), b"x").unwrap();
    let o = aism(
        &["index", "--clear", "-q"],
        &[("AISM_DATA_DIR", d.to_str().unwrap())],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(!d.join("index.db").exists());
}

#[test]
fn the_data_directory_follows_the_environment_order() {
    let base = TempDir::new();
    let p = |s: &str| base.path().join(s);
    let run = |vars: &[(&str, &str)]| {
        let mut all = vec![("HOME", p("home"))];
        let _ = &mut all;
        let _ = vars;
    };
    run(&[]);
    let claude = fixtures().to_str().unwrap().to_string();
    let go = |vars: &[(&str, String)]| {
        let v: Vec<(&str, &str)> = vars.iter().map(|(k, x)| (*k, x.as_str())).collect();
        aism(&["--claude-dir", &claude, "-q", "index"], &v)
    };
    let (x, h, a) = (
        p("xdg").display().to_string(),
        p("home").display().to_string(),
        p("explicit").display().to_string(),
    );
    assert_eq!(
        go(&[
            ("AISM_DATA_DIR", a.clone()),
            ("XDG_DATA_HOME", x.clone()),
            ("HOME", h.clone())
        ])
        .code,
        0
    );
    assert!(p("explicit/index.db").is_file());
    assert_eq!(go(&[("XDG_DATA_HOME", x), ("HOME", h.clone())]).code, 0);
    assert!(p("xdg/aism/index.db").is_file());
    assert_eq!(go(&[("HOME", h)]).code, 0);
    assert!(p("home/.local/share/aism/index.db").is_file());
    let none = go(&[]);
    assert_eq!(none.code, 1);
    assert!(none.stderr.contains("AISM_DATA_DIR"), "{}", none.stderr);
}

#[test]
fn the_index_is_never_placed_inside_a_tool_directory() {
    let claude = TempDir::new();
    claude.write(
        "p/a.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    let c = claude.path().to_str().unwrap();
    let inside = claude.path().join("p").join("idx");
    for args in [
        vec!["index"],
        vec!["search", "hi"],
        vec!["index", "--clear"],
    ] {
        let mut v = vec!["--claude-dir", c, "-q"];
        v.extend(args.iter());
        let o = aism(&v, &[("AISM_DATA_DIR", inside.to_str().unwrap())]);
        assert_eq!(o.code, 1, "{args:?}: {}", o.stderr);
        assert!(
            o.stderr.contains("search index inside a source directory"),
            "{}",
            o.stderr
        );
        assert!(!inside.exists());
    }
    // A directory of a tool that is not in use is protected too.
    let home = TempDir::new();
    let ag = home
        .path()
        .join(".gemini")
        .join("antigravity-cli")
        .join("data");
    let o = aism(
        &["--claude-dir", c, "--source", "claude", "-q", "index"],
        &[
            ("AISM_DATA_DIR", ag.to_str().unwrap()),
            ("HOME", home.path().to_str().unwrap()),
        ],
    );
    assert_eq!(o.code, 1, "{}", o.stderr);
    assert!(!ag.exists());
}

#[test]
fn a_damaged_index_is_rebuilt_with_a_warning() {
    let e = Env::new();
    e.run(&["-q", "index"]);
    fs::write(e.index_file(), b"garbage ".repeat(500)).unwrap();
    let o = e.run(&["search", "fixture"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stderr.contains("search index was rebuilt (corrupt)"),
        "{}",
        o.stderr
    );
    assert!(!rows(&o).is_empty());
    let ja = {
        fs::write(e.index_file(), b"garbage ".repeat(500)).unwrap();
        e.run(&["--lang", "ja", "search", "fixture"])
    };
    assert!(
        ja.stderr
            .contains("検索の索引を作り直しました (索引が壊れている)"),
        "{}",
        ja.stderr
    );
}

#[test]
fn output_is_localized() {
    let e = Env::new();
    let ja = e.run(&["--lang", "ja", "search", "fixture"]);
    assert!(
        ja.stdout.lines().next().unwrap().contains("時刻 (UTC)"),
        "{}",
        ja.stdout
    );
    assert!(ja.stdout.contains("ユーザー"), "{}", ja.stdout);
    assert!(ja.stderr.contains("追加"), "{}", ja.stderr);
    let miss = e.run(&["--lang", "ja", "search", "zzz-nothing"]);
    assert!(
        miss.stderr.contains("一致するものがありません"),
        "{}",
        miss.stderr
    );
}

#[test]
fn source_warnings_appear_while_updating_but_not_without_an_update() {
    let e = Env::new();
    let first = e.run(&["search", "fixture"]);
    assert!(first.stderr.contains("mystery_block"), "{}", first.stderr);
    let skipped = e.run(&["search", "fixture", "--no-update"]);
    assert!(
        !skipped.stderr.contains("mystery_block"),
        "{}",
        skipped.stderr
    );
}

#[test]
fn search_needs_words() {
    let e = Env::new();
    assert_eq!(e.run(&["search"]).code, 2);
    let o = e.run(&["--lang", "ja", "search"]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.starts_with("エラー: "), "{}", o.stderr);
}

#[test]
fn searching_does_not_change_the_sessions() {
    use std::path::Path;
    fn snapshot(p: &Path, out: &mut Vec<(String, u64, std::time::SystemTime)>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            let m = e.metadata().unwrap();
            if m.is_dir() {
                snapshot(&e.path(), out);
            } else {
                out.push((
                    e.path().display().to_string(),
                    m.len(),
                    m.modified().unwrap(),
                ));
            }
        }
    }
    let e = Env::new();
    let (mut before, mut after) = (Vec::new(), Vec::new());
    snapshot(&fixtures(), &mut before);
    snapshot(&ag_fixtures(), &mut before);
    e.run(&["-q", "search", "fixture"]);
    e.run(&["-q", "index", "--rebuild"]);
    snapshot(&fixtures(), &mut after);
    snapshot(&ag_fixtures(), &mut after);
    before.sort();
    after.sort();
    assert_eq!(before, after);
}

#[test]
fn help_describes_search_and_index_in_both_languages() {
    for lang in ["en", "ja"] {
        let help = aism(&["--help", "--lang", lang], &[]).stdout;
        for token in [
            "search",
            "index",
            "--rebuild",
            "--clear",
            "--no-update",
            "AISM_DATA_DIR",
            "--limit",
        ] {
            assert!(help.contains(token), "{lang}: help lacks {token}");
        }
    }
}
