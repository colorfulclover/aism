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
    assert!(lines[0].starts_with("ID"), "{}", lines[0]);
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
    let commands = ["list"];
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
