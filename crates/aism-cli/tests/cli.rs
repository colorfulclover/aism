mod common;

use std::fs;

use common::{TempDir, aism, fixtures};

const ID3: &str = "11111111-0000-4000-8000-000000000003";

fn fx() -> String {
    fixtures().to_str().unwrap().to_string()
}

#[test]
fn list_table_prints_one_row_per_session_newest_first() {
    let o = aism(&["--claude-dir", &fx(), "list"], &[]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let lines: Vec<_> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 8, "header + 7 sessions: {}", o.stdout);
    assert!(lines[0].starts_with("SOURCE  ID"), "{}", lines[0]);
    assert!(lines[1].starts_with("claude  "), "{}", lines[1]);
    assert!(lines[0].contains("TITLE"));
    // newest first: the "Question" session (updated 2026-01-07) leads.
    assert!(
        lines[1].contains("2026-01-07 00:00") && lines[1].ends_with("Question"),
        "{}",
        lines[1]
    );
    assert!(lines[7].ends_with("Greeting"), "{}", lines[7]);
}

#[test]
fn list_json_has_schema_version_and_ordered_fields() {
    let o = aism(
        &[
            "--claude-dir",
            &fx(),
            "list",
            "--format",
            "json",
            "--limit",
            "2",
        ],
        &[],
    );
    assert_eq!(o.code, 0);
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["schema_version"], 1);
    let sessions = v["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0]["title"], "Question");
    assert!(sessions[0]["updated_at"].as_str().unwrap().ends_with('Z'));
    assert!(sessions[0]["message_count"].is_number());
    let id = o.stdout.find("\"id\"").unwrap();
    let title = o.stdout.find("\"title\"").unwrap();
    let count = o.stdout.find("\"message_count\"").unwrap();
    assert!(id < title && title < count, "fields keep declaration order");
}

#[test]
fn limit_zero_and_empty_directory() {
    let o = aism(
        &[
            "--claude-dir",
            &fx(),
            "list",
            "--limit",
            "0",
            "--format",
            "json",
        ],
        &[],
    );
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert!(v["sessions"].as_array().unwrap().is_empty());

    let dir = TempDir::new();
    let o = aism(&["--claude-dir", dir.path().to_str().unwrap(), "list"], &[]);
    assert_eq!(o.code, 0);
    assert!(o.stderr.contains("no sessions found"), "{}", o.stderr);
    assert!(
        !o.stdout.contains("no sessions"),
        "stdout carries data only"
    );
}

#[test]
fn warnings_go_to_stderr_and_not_stdout() {
    let o = aism(&["--claude-dir", &fx(), "list"], &[]);
    assert!(o.stderr.starts_with("warning: "), "{}", o.stderr);
    assert!(o.stderr.contains("mystery_block"));
    assert!(!o.stdout.contains("mystery_block"));
    assert!(
        o.stderr.contains(&format!("{ID3}.jsonl")),
        "location is shown"
    );
}

#[test]
fn quiet_hides_warnings_and_verbose_shows_all_of_them() {
    let q = aism(&["--claude-dir", &fx(), "-q", "list"], &[]);
    assert_eq!(q.code, 0);
    assert_eq!(q.stderr, "");

    let dir = TempDir::new();
    for i in 0..8 {
        dir.write(
            &format!("p/s{i}.jsonl"),
            b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\nnot json\n",
        );
    }
    let d = dir.path().to_str().unwrap();
    let def = aism(&["--claude-dir", d, "list"], &[]);
    assert_eq!(
        def.stderr.matches("warning: ").count(),
        6,
        "5 + the summary: {}",
        def.stderr
    );
    assert!(def.stderr.contains("3 more warnings"), "{}", def.stderr);
    let verbose = aism(&["--claude-dir", d, "-v", "list"], &[]);
    assert_eq!(verbose.stderr.matches("warning: ").count(), 8);
    assert!(!verbose.stderr.contains("more warnings"));
    let both = aism(&["--claude-dir", d, "-q", "-v", "list"], &[]);
    assert_eq!(both.stderr, "", "quiet wins");
}

#[test]
fn missing_directory_warns_and_lists_nothing() {
    let o = aism(&["--claude-dir", "/definitely/not/here", "list"], &[]);
    assert_eq!(o.code, 0);
    assert!(
        o.stderr
            .contains("directory not found: /definitely/not/here"),
        "{}",
        o.stderr
    );
}

#[test]
fn source_directory_comes_from_the_environment() {
    let home = TempDir::new();
    home.write(
        ".claude/projects/p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"from home\"}}\n",
    );
    let h = home.path().to_str().unwrap();
    let o = aism(&["list"], &[("HOME", h)]);
    assert!(o.stdout.contains("from home"), "{}{}", o.stdout, o.stderr);

    let cfg = TempDir::new();
    cfg.write(
        "projects/p/xyz.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"from cfg\"}}\n",
    );
    let c = cfg.path().to_str().unwrap();
    let o = aism(&["list"], &[("HOME", h), ("CLAUDE_CONFIG_DIR", c)]);
    assert!(o.stdout.contains("from cfg") && !o.stdout.contains("from home"));

    let o = aism(&["list"], &[]);
    assert_eq!(o.code, 1, "no home directory is a runtime error");
    assert!(o.stderr.starts_with("error: "), "{}", o.stderr);
}

#[test]
fn reading_does_not_change_the_source() {
    let dir = TempDir::new();
    let p = dir.write(
        "p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    let before = (
        fs::read(&p).unwrap(),
        fs::metadata(&p).unwrap().modified().unwrap(),
    );
    aism(&["--claude-dir", dir.path().to_str().unwrap(), "list"], &[]);
    let after = (
        fs::read(&p).unwrap(),
        fs::metadata(&p).unwrap().modified().unwrap(),
    );
    assert_eq!(before, after);
}

#[test]
fn usage_errors_exit_2_with_a_hint_in_the_chosen_language() {
    let o = aism(&["list", "--formt", "x"], &[]);
    assert_eq!(o.code, 2);
    assert!(
        o.stderr.contains("unknown option or argument: --formt"),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains("aism --help"));
    assert_eq!(o.stdout, "");

    let o = aism(&["--lang", "ja", "list", "--format", "csv"], &[]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.starts_with("エラー: "), "{}", o.stderr);
    assert!(o.stderr.contains("csv"));

    let o = aism(&["bogus"], &[]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("bogus"), "{}", o.stderr);

    let o = aism(&[], &[]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("a command is required"), "{}", o.stderr);

    let o = aism(&["--lang", "xx", "list"], &[]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("\"xx\""));

    let o = aism(&["--limit", "3", "list"], &[]);
    assert_eq!(o.code, 2, "list options do not apply to other positions");
}

#[test]
fn language_precedence_flag_env_config_locale_default() {
    let cfg = TempDir::new();
    cfg.write("config.json", br#"{"schema_version":1,"language":"ja"}"#);
    let c = cfg.path().to_str().unwrap();
    // Every run triggers the same usage error; only its language varies.
    let msg = |args: &[&str], vars: &[(&str, &str)]| aism(args, vars).stderr;
    let ja = "エラー: ";
    let en = "error: ";

    assert!(msg(&["bogus"], &[]).starts_with(en), "default is English");
    assert!(
        msg(&["bogus"], &[("LANG", "ja_JP.UTF-8")]).starts_with(ja),
        "locale"
    );
    assert!(
        msg(
            &["bogus"],
            &[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "en_US.UTF-8")]
        )
        .starts_with(ja),
        "LC_ALL wins over LANG"
    );
    assert!(
        msg(&["bogus"], &[("LANG", "C")]).starts_with(en),
        "unreadable locale falls through"
    );
    assert!(
        msg(&["bogus"], &[("AISM_CONFIG_DIR", c)]).starts_with(ja),
        "config file"
    );
    assert!(
        msg(&["bogus"], &[("AISM_CONFIG_DIR", c), ("LANG", "en_US")]).starts_with(ja),
        "config beats locale"
    );
    assert!(
        msg(&["bogus"], &[("AISM_CONFIG_DIR", c), ("AISM_LANG", "en")]).starts_with(en),
        "env var beats config"
    );
    assert!(
        msg(&["--lang", "ja", "bogus"], &[("AISM_LANG", "en")]).starts_with(ja),
        "flag beats env var"
    );
    assert!(
        msg(&["--lang=ja", "bogus"], &[]).starts_with(ja),
        "--lang=VALUE form"
    );
    assert!(
        msg(&["bogus"], &[("AISM_LANG", "klingon"), ("LANG", "ja")]).starts_with(ja),
        "unreadable value is skipped"
    );
    assert!(
        msg(&["bogus"], &[("XDG_CONFIG_HOME", c)]).starts_with(en),
        "XDG dir has no aism/config.json"
    );
}

#[test]
fn config_file_location_follows_environment_order() {
    let base = TempDir::new();
    base.write("xdg/aism/config.json", br#"{"language":"ja"}"#);
    base.write("home/.config/aism/config.json", br#"{"language":"en"}"#);
    let xdg = base.path().join("xdg");
    let home = base.path().join("home");
    let (x, h) = (xdg.to_str().unwrap(), home.to_str().unwrap());
    assert!(
        aism(&["bogus"], &[("XDG_CONFIG_HOME", x), ("HOME", h)])
            .stderr
            .starts_with("エラー: ")
    );
    assert!(
        aism(&["bogus"], &[("HOME", h)])
            .stderr
            .starts_with("error: ")
    );
}

#[test]
fn broken_config_is_ignored_with_a_warning() {
    let cfg = TempDir::new();
    cfg.write("config.json", b"{not json");
    let c = cfg.path().to_str().unwrap();
    let o = aism(&["--claude-dir", &fx(), "list"], &[("AISM_CONFIG_DIR", c)]);
    assert_eq!(o.code, 0);
    assert!(o.stderr.contains("ignored the config file"), "{}", o.stderr);
    assert!(o.stdout.contains("Question"));
    let q = aism(
        &["--claude-dir", &fx(), "-q", "list"],
        &[("AISM_CONFIG_DIR", c)],
    );
    assert_eq!(q.stderr, "");
}

#[test]
fn list_output_is_localized() {
    let o = aism(&["--claude-dir", &fx(), "--lang", "ja", "list"], &[]);
    assert!(
        o.stdout.lines().next().unwrap().contains("タイトル"),
        "{}",
        o.stdout
    );
    assert!(o.stderr.starts_with("警告: "), "{}", o.stderr);
    assert!(o.stderr.contains("未知の種類のブロック"), "{}", o.stderr);
}

#[test]
fn help_and_version_print_to_stdout_in_the_chosen_language() {
    let en = aism(&["--help"], &[]);
    assert_eq!(en.code, 0);
    assert!(en.stdout.starts_with("aism - AI Session Manager"));
    assert_eq!(en.stderr, "");
    let ja = aism(&["list", "-h", "--lang", "ja"], &[]);
    assert!(ja.stdout.contains("使い方:"), "{}", ja.stdout);
    let v = aism(&["--version"], &[]);
    assert_eq!(v.stdout, format!("aism {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn help_mentions_every_option_in_every_language() {
    let options = [
        "--lang",
        "--claude-dir",
        "--quiet",
        "--verbose",
        "--help",
        "--version",
        "--format",
        "--limit",
    ];
    let commands = [
        "list",
        "show",
        "export",
        "--output",
        "--force",
        "--branches",
        "--thinking",
        "--no-thinking",
        "--tool-detail",
        "handoff",
        "--max-chars",
        "import",
        "--from-json",
        "--to",
        "--cwd",
        "--new-id",
        "--yes",
        "--dry-run",
        "backup create",
        "backup list",
        "backup verify",
        "restore",
    ];
    for lang in ["en", "ja"] {
        let help = aism(&["--help", "--lang", lang], &[]).stdout;
        for token in options.iter().chain(commands.iter()) {
            assert!(help.contains(token), "{lang}: help lacks {token}");
        }
    }
}

struct FailingWriter(std::io::ErrorKind);

impl std::io::Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(self.0.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn run_with_stdout(kind: std::io::ErrorKind) -> (u8, String) {
    let args: Vec<String> = ["aism", "--claude-dir", &fx(), "-q", "list"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut err = Vec::new();
    let code = aism_cli::run(
        &args,
        &aism_cli::Env::default(),
        &mut FailingWriter(kind),
        &mut err,
    );
    (code, String::from_utf8(err).unwrap())
}

#[test]
fn a_closed_pipe_is_a_quiet_success_but_other_write_errors_fail() {
    let (code, err) = run_with_stdout(std::io::ErrorKind::BrokenPipe);
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, err) = run_with_stdout(std::io::ErrorKind::PermissionDenied);
    assert_eq!(code, 1);
    assert!(err.starts_with("error: "), "{err}");
}

const ID1: &str = "11111111-0000-4000-8000-000000000001";
const ID2: &str = "11111111-0000-4000-8000-000000000002";
const ID7: &str = "11111111-0000-4000-8000-000000000007";

fn show(args: &[&str]) -> common::Out {
    let fx = fx();
    let mut a = vec!["--claude-dir", fx.as_str(), "-q"];
    a.extend_from_slice(args);
    aism(&a, &[])
}

#[test]
fn show_prints_markdown_for_a_full_id_and_for_a_unique_prefix() {
    let full = show(&["show", ID1]);
    assert_eq!(full.code, 0, "{}", full.stderr);
    assert!(full.stdout.starts_with("# Greeting\n"), "{}", full.stdout);
    assert!(full.stdout.contains("## User") && full.stdout.contains("## Assistant"));
    let same_head = show(&["show", &ID1[..ID1.len() - 1]]);
    assert_eq!(
        same_head.code, 1,
        "the fixtures share a long head, so this prefix is ambiguous"
    );

    let dir = TempDir::new();
    let row = b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n";
    dir.write("p/aaa111.jsonl", row);
    dir.write("p/bbb222.jsonl", row);
    let d = dir.path().to_str().unwrap();
    let unique = aism(&["--claude-dir", d, "-q", "show", "aaa"], &[]);
    let exact = aism(&["--claude-dir", d, "-q", "show", "aaa111"], &[]);
    assert_eq!(unique.code, 0);
    assert!(!unique.stdout.is_empty());
    assert_eq!(
        unique.stdout, exact.stdout,
        "a unique prefix selects the same session"
    );
    assert!(unique.stdout.contains("aaa111") && !unique.stdout.contains("bbb222"));
}

#[test]
fn ambiguous_unknown_and_empty_ids_are_errors_listing_candidates() {
    let o = show(&["show", "11111111"]);
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert!(o.stderr.starts_with("error: "), "{}", o.stderr);
    assert_eq!(
        o.stderr
            .matches("11111111-0000-4000-8000-00000000000")
            .count(),
        5,
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains("(and 2 more)"), "{}", o.stderr);

    let o = show(&["show", "zzz"]);
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains("session not found: zzz"), "{}", o.stderr);

    let o = show(&["show", ""]);
    assert_eq!(o.code, 1);

    let o = show(&["--lang", "ja", "show", "11111111"]);
    assert!(
        o.stderr.contains("複数あります") && o.stderr.contains("ほか 2 件"),
        "{}",
        o.stderr
    );

    let o = show(&["show"]);
    assert_eq!(o.code, 2, "the id is required");
}

#[test]
fn id_with_path_separators_is_not_found() {
    let o = show(&["show", "../etc/passwd"]);
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
}

#[test]
fn content_options_reach_the_exporter() {
    let plain = show(&["show", ID2]);
    assert!(
        !plain.stdout.contains("Thinking"),
        "thinking is left out by default"
    );
    let with = show(&["show", ID2, "--thinking"]);
    assert!(with.stdout.contains("Thinking"), "{}", with.stdout);
    let without_json = show(&["export", ID2, "--format", "json", "--no-thinking"]);
    assert!(!without_json.stdout.contains("\"type\": \"thinking\""));
    let json = show(&["export", ID2, "--format", "json"]);
    assert!(
        json.stdout.contains("\"type\": \"thinking\""),
        "JSON includes thinking by default"
    );

    let omit = show(&["show", ID2, "--tool-detail", "omit"]);
    let full = show(&["show", ID2, "--tool-detail", "full"]);
    assert!(omit.stdout.len() < full.stdout.len());

    let active = show(&["show", ID7]);
    let all = show(&["show", ID7, "--branches", "all"]);
    assert!(!active.stdout.contains("abandoned branch"));
    assert!(all.stdout.contains("abandoned branch"), "{}", all.stdout);
    let json_active = show(&["export", ID7, "--format", "json", "--branches", "active"]);
    assert!(!json_active.stdout.contains("\"abandoned\""));
    let json_default = show(&["export", ID7, "--format", "json"]);
    assert!(
        json_default.stdout.contains("\"abandoned\""),
        "JSON keeps abandoned branches by default"
    );
}

#[test]
fn conflicting_and_invalid_content_options_are_usage_errors() {
    let o = show(&["show", ID1, "--thinking", "--no-thinking"]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("cannot be used together"), "{}", o.stderr);
    let o = show(&["show", ID1, "--tool-detail", "lots"]);
    assert_eq!(o.code, 2);
    let o = show(&["--lang", "ja", "show", ID1, "--branches", "some"]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("エラー: "), "{}", o.stderr);
}

#[test]
fn markdown_follows_the_chosen_language_and_json_does_not() {
    let ja = show(&["--lang", "ja", "show", ID1]);
    assert!(ja.stdout.contains("## ユーザー"), "{}", ja.stdout);
    let en = show(&["--lang", "en", "show", ID1]);
    assert!(en.stdout.contains("## User"));
    let jj = show(&["--lang", "ja", "export", ID1, "--format", "json"]);
    let je = show(&["--lang", "en", "export", ID1, "--format", "json"]);
    assert_eq!(jj.stdout, je.stdout);
}

#[test]
fn export_to_stdout_matches_show() {
    let a = show(&["show", ID2]);
    let b = show(&["export", ID2]);
    assert_eq!(a.stdout, b.stdout);
}

#[test]
fn export_writes_a_file_and_refuses_to_overwrite_without_force() {
    let dir = TempDir::new();
    let out = dir.path().join("out.md");
    let o = out.to_str().unwrap();
    let first = aism(&["--claude-dir", &fx(), "export", ID1, "-o", o], &[]);
    assert_eq!(first.code, 0, "{}", first.stderr);
    assert_eq!(first.stdout, "", "nothing on stdout when writing a file");
    assert!(first.stderr.contains("wrote "), "{}", first.stderr);
    let content = fs::read_to_string(&out).unwrap();
    assert!(content.starts_with("# Greeting"));

    fs::write(&out, "precious").unwrap();
    let again = aism(&["--claude-dir", &fx(), "-q", "export", ID1, "-o", o], &[]);
    assert_eq!(again.code, 1);
    assert!(again.stderr.contains("already exists"), "{}", again.stderr);
    assert_eq!(
        fs::read_to_string(&out).unwrap(),
        "precious",
        "the file is untouched"
    );

    let forced = aism(
        &[
            "--claude-dir",
            &fx(),
            "-q",
            "export",
            ID1,
            "-o",
            o,
            "--force",
        ],
        &[],
    );
    assert_eq!(forced.code, 0);
    assert!(fs::read_to_string(&out).unwrap().starts_with("# Greeting"));
}

#[test]
fn a_failed_export_does_not_create_the_file() {
    let dir = TempDir::new();
    let out = dir.path().join("never.md");
    let o = aism(
        &[
            "--claude-dir",
            &fx(),
            "-q",
            "export",
            "zzz",
            "-o",
            out.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(o.code, 1);
    assert!(!out.exists());
}

#[test]
fn writing_inside_the_source_directory_is_always_refused() {
    let src = TempDir::new();
    src.write(
        "p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    let s = src.path().to_str().unwrap();
    let inside = src.path().join("p").join("out.md");
    let new_subdir = src.path().join("new").join("deep.md");
    for path in [&inside, &new_subdir] {
        for force in [false, true] {
            let mut args = vec![
                "--claude-dir",
                s,
                "-q",
                "export",
                "abc",
                "-o",
                path.to_str().unwrap(),
            ];
            if force {
                args.push("--force");
            }
            let o = aism(&args, &[]);
            assert_eq!(o.code, 1, "{path:?} force={force}");
            assert!(o.stderr.contains("source directory"), "{}", o.stderr);
            assert!(!path.exists());
        }
    }
    // Overwriting the session file itself must not be possible.
    let session = src.path().join("p").join("abc.jsonl");
    let before = fs::read(&session).unwrap();
    let o = aism(
        &[
            "--claude-dir",
            s,
            "-q",
            "export",
            "abc",
            "-o",
            session.to_str().unwrap(),
            "--force",
        ],
        &[],
    );
    assert_eq!(o.code, 1);
    assert_eq!(fs::read(&session).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn a_symlink_into_the_source_directory_is_refused_too() {
    let src = TempDir::new();
    src.write(
        "p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    let elsewhere = TempDir::new();
    let link = elsewhere.path().join("link");
    std::os::unix::fs::symlink(src.path(), &link).unwrap();
    let target = link.join("p").join("out.md");
    let o = aism(
        &[
            "--claude-dir",
            src.path().to_str().unwrap(),
            "-q",
            "export",
            "abc",
            "-o",
            target.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(o.code, 1);
    assert!(!src.path().join("p").join("out.md").exists());
}

#[test]
fn a_sibling_directory_with_the_same_prefix_is_allowed() {
    let base = TempDir::new();
    base.write(
        "projects/p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    std::fs::create_dir_all(base.path().join("projects-out")).unwrap();
    let out = base.path().join("projects-out").join("a.md");
    let o = aism(
        &[
            "--claude-dir",
            base.path().join("projects").to_str().unwrap(),
            "-q",
            "export",
            "abc",
            "-o",
            out.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(out.exists());
}

#[test]
fn export_does_not_change_the_source() {
    let src = TempDir::new();
    let p = src.write(
        "p/abc.jsonl",
        b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n",
    );
    let before = (
        fs::read(&p).unwrap(),
        fs::metadata(&p).unwrap().modified().unwrap(),
    );
    let out = TempDir::new();
    aism(
        &[
            "--claude-dir",
            src.path().to_str().unwrap(),
            "-q",
            "export",
            "abc",
            "-o",
            out.path().join("o.json").to_str().unwrap(),
            "--format",
            "json",
        ],
        &[],
    );
    let after = (
        fs::read(&p).unwrap(),
        fs::metadata(&p).unwrap().modified().unwrap(),
    );
    assert_eq!(before, after);
}

#[test]
fn export_json_is_valid_and_warnings_stay_off_stdout() {
    let o = aism(
        &[
            "--claude-dir",
            &fx(),
            "export",
            "11111111-0000-4000-8000-000000000003",
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(o.code, 0);
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert!(o.stderr.contains("mystery_block"), "{}", o.stderr);
}

#[test]
fn an_exact_id_wins_over_longer_ids_that_share_its_prefix() {
    let dir = TempDir::new();
    let row = b"{\"type\":\"user\",\"uuid\":\"u\",\"message\":{\"content\":\"hi\"}}\n";
    dir.write("p/ab.jsonl", row);
    dir.write("p/abc.jsonl", row);
    let d = dir.path().to_str().unwrap();
    let exact = aism(&["--claude-dir", d, "-q", "show", "ab"], &[]);
    assert_eq!(exact.code, 0, "{}", exact.stderr);
    assert!(exact.stdout.contains("Session: ab\n"), "{}", exact.stdout);
    let other = aism(&["--claude-dir", d, "-q", "show", "abc"], &[]);
    assert!(other.stdout.contains("Session: abc\n"));
}
