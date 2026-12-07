mod common;

use std::fs;
use std::path::Path;

use common::{TempDir, ag_fixtures, aism, fixtures};

const AG1: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const AG4: &str = "aaaaaaaa-0000-4000-8000-000000000004";
const CL1: &str = "11111111-0000-4000-8000-000000000001";
const ROW: &[u8] = b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n";
const AG_ROW: &[u8] = br#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-03-01T00:00:00Z","content":"from antigravity"}"#;

fn dirs() -> (String, String) {
    (
        fixtures().to_str().unwrap().to_string(),
        ag_fixtures().to_str().unwrap().to_string(),
    )
}

/// Runs with both fixture directories and warnings silenced.
fn both(args: &[&str]) -> common::Out {
    let (c, a) = dirs();
    let mut v = vec![
        "--claude-dir",
        c.as_str(),
        "--antigravity-dir",
        a.as_str(),
        "-q",
    ];
    v.extend_from_slice(args);
    aism(&v, &[])
}

fn rows(o: &common::Out) -> Vec<Vec<String>> {
    o.stdout
        .lines()
        .skip(1)
        .map(|l| l.split_whitespace().map(str::to_string).collect())
        .collect()
}

#[test]
fn list_merges_all_tools_newest_first_with_a_source_column() {
    let o = both(&["list"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let header: Vec<_> = o
        .stdout
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(header[0], "SOURCE");
    assert_eq!(header[1], "ID");
    let r = rows(&o);
    assert_eq!(r.len(), 10, "3 antigravity + 7 claude: {}", o.stdout);
    let sources: Vec<_> = r.iter().map(|x| x[0].as_str()).collect();
    assert_eq!(
        &sources[..3],
        ["antigravity"; 3],
        "February 2026 sessions come first"
    );
    assert_eq!(&sources[3..], ["claude"; 7]);
}

#[test]
fn source_option_selects_one_tool() {
    let only_ag = both(&["--source", "antigravity", "list"]);
    assert_eq!(rows(&only_ag).len(), 3);
    assert!(rows(&only_ag).iter().all(|r| r[0] == "antigravity"));
    let only_claude = both(&["--source", "claude", "list"]);
    assert_eq!(rows(&only_claude).len(), 7);
    let after = both(&["list", "--source", "claude"]);
    assert_eq!(
        after.stdout, only_claude.stdout,
        "the option works on either side of the command"
    );
}

#[test]
fn json_lists_carry_the_source() {
    let o = both(&["list", "--format", "json", "--limit", "4"]);
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["schema_version"], 1);
    let s: Vec<_> = v["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["source"].as_str().unwrap())
        .collect();
    assert_eq!(
        s,
        ["antigravity", "antigravity", "antigravity", "claude"],
        "the limit applies after merging"
    );
    let first = o.stdout.find("\"source\"").unwrap();
    assert!(
        first < o.stdout.find("\"id\"").unwrap(),
        "source comes first"
    );
}

#[test]
fn unknown_source_is_a_usage_error_naming_the_valid_ones() {
    let o = both(&["--source", "zzz", "list"]);
    assert_eq!(o.code, 2);
    assert!(
        o.stderr.contains("zzz")
            && o.stderr.contains("cursor")
            && o.stderr.contains("claude")
            && o.stderr.contains("antigravity"),
        "{}",
        o.stderr
    );
    let ja = aism(&["--lang", "ja", "--source", "zzz", "list"], &[]);
    assert_eq!(ja.code, 2);
    assert!(ja.stderr.starts_with("エラー: "), "{}", ja.stderr);
}

#[test]
fn a_tool_that_is_not_installed_is_skipped_quietly() {
    let home = TempDir::new();
    home.write(".claude/projects/p/abc.jsonl", ROW);
    let h = home.path().to_str().unwrap();
    let o = aism(&["list"], &[("HOME", h)]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        o.stderr, "",
        "no warning for the missing Antigravity directory"
    );
    assert_eq!(rows(&o).len(), 1);
    assert_eq!(rows(&o)[0][0], "claude");
}

#[test]
fn a_tool_that_is_named_or_given_a_directory_warns_when_it_is_missing() {
    let home = TempDir::new();
    home.write(".claude/projects/p/abc.jsonl", ROW);
    let h = home.path().to_str().unwrap();
    let named = aism(&["--source", "antigravity", "list"], &[("HOME", h)]);
    assert_eq!(named.code, 0);
    assert!(
        named.stderr.contains("directory not found"),
        "{}",
        named.stderr
    );
    assert!(
        named.stderr.contains(".gemini/antigravity-cli"),
        "{}",
        named.stderr
    );

    let given = aism(
        &["--antigravity-dir", "/definitely/not/here", "list"],
        &[("HOME", h)],
    );
    assert!(
        given
            .stderr
            .contains("directory not found: /definitely/not/here"),
        "{}",
        given.stderr
    );
    assert_eq!(rows(&given).len(), 1, "the other tool is still listed");
}

#[test]
fn tools_are_found_from_the_home_directory() {
    let home = TempDir::new();
    home.write(".claude/projects/p/abc.jsonl", ROW);
    home.write(
        ".gemini/antigravity-cli/brain/agid/.system_generated/logs/transcript_full.jsonl",
        AG_ROW,
    );
    let h = home.path().to_str().unwrap();
    let o = aism(&["list"], &[("HOME", h)]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let sources: Vec<_> = rows(&o).iter().map(|r| r[0].clone()).collect();
    // The Claude row has no timestamps, so its file time (now) is newer than March 2026.
    assert_eq!(sources, ["claude", "antigravity"]);
}

#[test]
fn without_a_home_directory_no_tool_can_be_found() {
    let o = aism(&["list"], &[]);
    assert_eq!(o.code, 1);
    assert!(o.stderr.starts_with("error: "), "{}", o.stderr);
    // One tool with an explicit directory is enough to work.
    let (c, _) = dirs();
    let ok = aism(&["--claude-dir", &c, "-q", "list"], &[]);
    assert_eq!(ok.code, 0);
    assert_eq!(
        rows(&ok).len(),
        7,
        "only the tool with a known directory is listed"
    );
}

#[test]
fn show_and_export_accept_qualified_and_unqualified_ids() {
    let q = both(&["show", &format!("antigravity:{AG1}")]);
    assert_eq!(q.code, 0, "{}", q.stderr);
    assert!(q.stdout.starts_with("# Fixture Title\n"), "{}", q.stdout);
    let u = both(&["show", AG1]);
    assert_eq!(u.stdout, q.stdout, "a unique id needs no qualifier");
    let c = both(&["show", &format!("claude:{CL1}")]);
    assert!(c.stdout.starts_with("# Greeting\n"), "{}", c.stdout);
    let wrong = both(&["show", &format!("claude:{AG1}")]);
    assert_eq!(wrong.code, 1, "the id exists only in the other tool");
    assert!(wrong.stderr.contains("not found"), "{}", wrong.stderr);
    let unknown = both(&["show", &format!("cursor:{AG1}")]);
    assert_eq!(
        unknown.code, 1,
        "an unknown qualifier is just part of an id that does not exist"
    );
}

#[test]
fn antigravity_content_is_exported_with_tool_calls() {
    let md = both(&["show", AG1, "--tool-detail", "full", "--thinking"]);
    assert!(md.stdout.contains("read_file"), "{}", md.stdout);
    assert!(md.stdout.contains("file body"), "{}", md.stdout);
    assert!(
        md.stdout.contains("plan the work"),
        "thinking is shown on request"
    );
    let js = both(&["export", AG1, "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&js.stdout).unwrap();
    assert_eq!(v["session"]["id"], AG1);
    assert_eq!(v["session"]["cwd"], "/work/my app");
}

#[test]
fn the_same_id_in_two_tools_must_be_qualified() {
    let claude = TempDir::new();
    claude.write("p/dup.jsonl", ROW);
    let ag = TempDir::new();
    ag.write(
        "brain/dup/.system_generated/logs/transcript_full.jsonl",
        AG_ROW,
    );
    let (c, a) = (claude.path().to_str().unwrap(), ag.path().to_str().unwrap());
    let run = |extra: &[&str]| {
        let mut v = vec!["--claude-dir", c, "--antigravity-dir", a, "-q"];
        v.extend_from_slice(extra);
        aism(&v, &[])
    };
    let amb = run(&["show", "dup"]);
    assert_eq!(amb.code, 1);
    assert!(
        amb.stderr.contains("claude:dup") && amb.stderr.contains("antigravity:dup"),
        "{}",
        amb.stderr
    );
    assert!(run(&["show", "claude:dup"]).stdout.contains("hi"));
    assert!(
        run(&["show", "antigravity:dup"])
            .stdout
            .contains("from antigravity")
    );
    assert!(
        run(&["--source", "claude", "show", "dup"])
            .stdout
            .contains("hi"),
        "--source narrows the search"
    );
    assert!(
        run(&["--source", "antigravity", "show", "dup"])
            .stdout
            .contains("from antigravity")
    );
}

#[test]
fn prefixes_are_matched_across_tools_and_candidates_carry_the_tool() {
    let o = both(&["show", "aaaaaaaa"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stderr.contains(&format!("antigravity:{AG1}")),
        "{}",
        o.stderr
    );
    let o = both(&["show", "11111111"]);
    assert!(o.stderr.contains("claude:11111111-"), "{}", o.stderr);
    assert!(o.stderr.contains("and 2 more"), "{}", o.stderr);
    let mixed = both(&["--source", "antigravity", "show", "1111"]);
    assert_eq!(mixed.code, 1, "--source hides the other tool's ids");
}

#[test]
fn writing_inside_any_known_tool_directory_is_refused_even_if_unused() {
    let claude = TempDir::new();
    claude.write("p/abc.jsonl", ROW);
    let ag = TempDir::new();
    ag.write(
        "brain/x/.system_generated/logs/transcript_full.jsonl",
        AG_ROW,
    );
    let (c, a) = (claude.path().to_str().unwrap(), ag.path().to_str().unwrap());
    let target = ag.path().join("brain").join("out.md");
    let o = aism(
        &[
            "--claude-dir",
            c,
            "--antigravity-dir",
            a,
            "--source",
            "claude",
            "-q",
            "export",
            "abc",
            "-o",
            target.to_str().unwrap(),
            "--force",
        ],
        &[],
    );
    assert_eq!(o.code, 1, "{}", o.stderr);
    assert!(o.stderr.contains("source directory"), "{}", o.stderr);
    assert!(!target.exists());

    // The default location under HOME is protected too, without any flag.
    let home = TempDir::new();
    home.write(".claude/projects/p/abc.jsonl", ROW);
    home.write(".gemini/antigravity-cli/keep.txt", b"x");
    let t = home
        .path()
        .join(".gemini")
        .join("antigravity-cli")
        .join("out.md");
    let o = aism(
        &[
            "--source",
            "claude",
            "-q",
            "export",
            "abc",
            "-o",
            t.to_str().unwrap(),
        ],
        &[("HOME", home.path().to_str().unwrap())],
    );
    assert_eq!(o.code, 1, "{}", o.stderr);
    assert!(!t.exists());
    // A directory outside every tool directory is fine.
    let ok = home.path().join("out.md");
    let o = aism(
        &["-q", "export", "abc", "-o", ok.to_str().unwrap()],
        &[("HOME", home.path().to_str().unwrap())],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
}

#[test]
fn reading_both_tools_does_not_change_their_files() {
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
    let mut before = Vec::new();
    snapshot(&ag_fixtures(), &mut before);
    before.sort();
    both(&["list"]);
    both(&["show", AG1]);
    both(&["export", AG4, "--format", "json"]);
    let mut after = Vec::new();
    snapshot(&ag_fixtures(), &mut after);
    after.sort();
    assert_eq!(before, after);
}

#[test]
fn warnings_of_both_tools_are_shown_and_localized() {
    let (c, a) = dirs();
    let en = aism(&["--claude-dir", &c, "--antigravity-dir", &a, "list"], &[]);
    assert!(
        en.stderr.contains("mystery_block"),
        "claude warning: {}",
        en.stderr
    );
    assert!(
        en.stderr.contains("MODEL/MYSTERY"),
        "antigravity warning: {}",
        en.stderr
    );
    let ja = aism(
        &[
            "--lang",
            "ja",
            "--claude-dir",
            &c,
            "--antigravity-dir",
            &a,
            "list",
        ],
        &[],
    );
    assert!(
        ja.stderr.contains("MODEL/MYSTERY") && !ja.stderr.contains("skipped a step"),
        "{}",
        ja.stderr
    );
    assert!(ja.stderr.contains("未知の種類のステップ"), "{}", ja.stderr);
}

#[test]
fn help_describes_the_new_options_in_both_languages() {
    for lang in ["en", "ja"] {
        let help = aism(&["--help", "--lang", lang], &[]).stdout;
        for token in [
            "--source",
            "--antigravity-dir",
            "--cursor-dir",
            "--cursor-app-dir",
            "claude",
            "antigravity",
            "cursor",
            "claude:",
        ] {
            assert!(help.contains(token), "{lang}: help lacks {token}");
        }
    }
}

#[test]
fn the_source_option_does_not_break_config_commands() {
    let dir = TempDir::new();
    let c = dir.path().to_str().unwrap();
    let o = aism(
        &["--source", "claude", "config", "show"],
        &[("AISM_CONFIG_DIR", c)],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
}

#[test]
fn a_subagent_conversation_is_hidden_from_the_list_but_can_be_shown_by_its_full_id() {
    let id = "aaaaaaaa-0000-4000-8000-000000000003";
    let listed = both(&["list", "--format", "json"]);
    assert!(!listed.stdout.contains(id), "subagent runs are not listed");
    let o = both(&["show", id]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("Subagent answer"), "{}", o.stdout);
    let q = both(&["show", &format!("antigravity:{id}")]);
    assert_eq!(q.stdout, o.stdout);
    let partial = both(&["show", &id[..30]]);
    assert_eq!(partial.code, 1, "a prefix only matches listed sessions");
}

#[test]
fn equal_times_are_ordered_by_tool_then_id() {
    let claude = TempDir::new();
    claude.write(
        "p/aaa.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"timestamp\":\"2026-03-01T00:00:00Z\",\"message\":{\"content\":\"c\"}}\n",
    );
    let ag = TempDir::new();
    ag.write(
        "brain/zzz/.system_generated/logs/transcript_full.jsonl",
        AG_ROW,
    );
    let (c, a) = (claude.path().to_str().unwrap(), ag.path().to_str().unwrap());
    let o = aism(
        &["--claude-dir", c, "--antigravity-dir", a, "-q", "list"],
        &[],
    );
    let r = rows(&o);
    assert_eq!(
        r[0][0..2],
        ["antigravity", "zzz"],
        "the tool name decides before the id"
    );
    assert_eq!(r[1][0..2], ["claude", "aaa"]);
}
