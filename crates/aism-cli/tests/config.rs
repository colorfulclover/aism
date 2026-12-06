mod common;

use std::fs;

use common::{TempDir, aism};

fn cfg_env(dir: &TempDir) -> String {
    dir.path().to_str().unwrap().to_string()
}

fn file(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("config.json")
}

fn json(dir: &TempDir) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(file(dir)).unwrap()).unwrap()
}

#[test]
fn set_saves_the_language_and_later_runs_use_it() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    let env = [("AISM_CONFIG_DIR", c.as_str())];

    let o = aism(&["config", "set", "language", "ja"], &env);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "");
    let v = json(&dir);
    assert_eq!(v["language"], "ja");
    assert_eq!(v["schema_version"], 1);

    assert_eq!(aism(&["config", "get", "language"], &env).stdout, "ja\n");
    assert!(aism(&["bogus"], &env).stderr.starts_with("エラー: "));
    // The next set replaces the value.
    aism(&["config", "set", "language", "en"], &env);
    assert_eq!(json(&dir)["language"], "en");
}

#[test]
fn set_normalizes_language_tags_and_rejects_unknown_ones() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    let env = [("AISM_CONFIG_DIR", c.as_str())];
    assert_eq!(
        aism(&["config", "set", "language", "ja_JP.UTF-8"], &env).code,
        0
    );
    assert_eq!(json(&dir)["language"], "ja");

    let bad = aism(&["config", "set", "language", "klingon"], &env);
    assert_eq!(bad.code, 2);
    assert!(bad.stderr.contains("klingon"), "{}", bad.stderr);
    assert_eq!(
        json(&dir)["language"],
        "ja",
        "a rejected value changes nothing"
    );

    assert_eq!(
        aism(&["config", "set", "language"], &env).code,
        2,
        "value is required"
    );
    assert_eq!(
        aism(&["config", "set", "color", "red"], &env).code,
        2,
        "unknown key"
    );
    assert_eq!(aism(&["config"], &env).code, 2, "action is required");
}

#[test]
fn unknown_keys_are_preserved_when_saving_and_removing() {
    let dir = TempDir::new();
    fs::write(
        file(&dir),
        r#"{"schema_version":1,"language":"ja","future":{"a":[1,2]}}"#,
    )
    .unwrap();
    let c = cfg_env(&dir);
    let env = [("AISM_CONFIG_DIR", c.as_str())];
    aism(&["config", "set", "language", "en"], &env);
    let v = json(&dir);
    assert_eq!(v["future"]["a"], serde_json::json!([1, 2]));
    assert_eq!(v["language"], "en");
    aism(&["config", "unset", "language"], &env);
    let v = json(&dir);
    assert!(v.get("language").is_none());
    assert_eq!(v["future"]["a"], serde_json::json!([1, 2]));
}

#[test]
fn unset_and_get_when_nothing_is_saved() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    let env = [("AISM_CONFIG_DIR", c.as_str())];
    let get = aism(&["config", "get", "language"], &env);
    assert_eq!((get.code, get.stdout.as_str()), (0, ""));
    assert_eq!(aism(&["config", "unset", "language"], &env).code, 0);
    aism(&["config", "set", "language", "ja"], &env);
    aism(&["config", "unset", "language"], &env);
    assert_eq!(aism(&["config", "get", "language"], &env).stdout, "");
    assert!(
        aism(&["bogus"], &env).stderr.starts_with("error: "),
        "back to the default"
    );
}

#[test]
fn the_config_directory_is_created_when_missing() {
    let base = TempDir::new();
    let nested = base.path().join("a").join("b");
    let n = nested.to_str().unwrap();
    let o = aism(
        &["config", "set", "language", "ja"],
        &[("AISM_CONFIG_DIR", n)],
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(nested.join("config.json").is_file());
}

#[test]
fn saving_leaves_no_temporary_files() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    for v in ["ja", "en", "ja"] {
        aism(
            &["config", "set", "language", v],
            &[("AISM_CONFIG_DIR", c.as_str())],
        );
    }
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["config.json"]);
}

#[test]
fn a_broken_config_is_never_overwritten() {
    let dir = TempDir::new();
    fs::write(file(&dir), "{broken").unwrap();
    let c = cfg_env(&dir);
    let env = [("AISM_CONFIG_DIR", c.as_str())];
    for args in [
        ["config", "set", "language", "ja"].as_slice(),
        ["config", "unset", "language"].as_slice(),
    ] {
        let o = aism(args, &env);
        assert_eq!(o.code, 1, "{args:?}");
        assert!(o.stderr.contains("left unchanged"), "{}", o.stderr);
        assert_eq!(fs::read_to_string(file(&dir)).unwrap(), "{broken");
    }
    fs::write(file(&dir), "[1,2]").unwrap();
    assert_eq!(aism(&["config", "set", "language", "ja"], &env).code, 1);
    assert_eq!(fs::read_to_string(file(&dir)).unwrap(), "[1,2]");
}

#[test]
fn no_location_is_a_clear_error() {
    let o = aism(&["config", "set", "language", "ja"], &[]);
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains("AISM_CONFIG_DIR"), "{}", o.stderr);
}

#[test]
fn a_write_failure_is_reported_as_an_io_error() {
    let base = TempDir::new();
    let blocker = base.path().join("file");
    fs::write(&blocker, "x").unwrap();
    // A directory cannot be created below a regular file.
    let bad = blocker.join("sub");
    let o = aism(
        &["config", "set", "language", "ja"],
        &[("AISM_CONFIG_DIR", bad.to_str().unwrap())],
    );
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains("error: I/O error"), "{}", o.stderr);
    assert!(
        !o.stderr.contains("left unchanged"),
        "an I/O failure is not a broken file"
    );
    assert_eq!(fs::read_to_string(&blocker).unwrap(), "x");
}

#[test]
fn show_reports_the_effective_language_and_where_it_came_from() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    let show = |args: &[&str], env: &[(&str, &str)]| aism(args, env).stdout;

    let env0 = [("AISM_CONFIG_DIR", c.as_str())];
    let d = show(&["config", "show"], &env0);
    assert!(d.starts_with("language: en (default)\n"), "{d}");
    assert!(d.contains(&format!("config file: {c}/config.json")), "{d}");

    let l = show(
        &["config", "show"],
        &[("AISM_CONFIG_DIR", c.as_str()), ("LANG", "ja_JP.UTF-8")],
    );
    assert!(
        l.starts_with("言語: ja (OS のロケール)"),
        "the output follows the language: {l}"
    );

    aism(&["config", "set", "language", "ja"], &env0);
    let f = show(&["--lang", "en", "config", "show"], &env0);
    assert!(f.starts_with("language: en (--lang)"), "{f}");
    let e = show(
        &["config", "show"],
        &[("AISM_CONFIG_DIR", c.as_str()), ("AISM_LANG", "en")],
    );
    assert!(e.starts_with("language: en (AISM_LANG)"), "{e}");
    let cf = show(&["--lang", "ja", "config", "show"], &env0);
    assert!(cf.starts_with("言語: ja (--lang)"), "{cf}");
    let from_file = show(&["config", "show"], &env0);
    assert!(
        from_file.starts_with("言語: ja (設定ファイル)"),
        "{from_file}"
    );
    assert!(show(&["config", "show"], &[]).contains("(location unknown)"));

    let en_locale = show(
        &["config", "show"],
        &[
            ("AISM_CONFIG_DIR", c.as_str()),
            ("AISM_LANG", "en"),
            ("LANG", "ja"),
        ],
    );
    assert!(
        en_locale.starts_with("language: en (AISM_LANG)"),
        "{en_locale}"
    );
    let other = TempDir::new();
    let o = other.path().to_str().unwrap();
    let en_loc = show(
        &["config", "show"],
        &[("AISM_CONFIG_DIR", o), ("LANG", "en_US.UTF-8")],
    );
    assert!(en_loc.starts_with("language: en (OS locale)"), "{en_loc}");
}

#[test]
fn messages_after_saving_are_localized_and_quiet_hides_them() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    let env = [("AISM_CONFIG_DIR", c.as_str())];
    let o = aism(&["--lang", "ja", "config", "set", "language", "en"], &env);
    assert!(o.stderr.contains("保存しました"), "{}", o.stderr);
    let q = aism(&["-q", "config", "set", "language", "ja"], &env);
    assert_eq!(q.stderr, "");
    let u = aism(&["--lang", "en", "config", "unset", "language"], &env);
    assert!(u.stderr.contains("removed language"), "{}", u.stderr);
}

#[test]
fn config_commands_never_touch_the_claude_directory() {
    let dir = TempDir::new();
    let c = cfg_env(&dir);
    let o = aism(
        &["--claude-dir", "/definitely/not/here", "config", "show"],
        &[("AISM_CONFIG_DIR", c.as_str())],
    );
    assert_eq!(o.code, 0);
    assert_eq!(o.stderr, "", "no source warning for config commands");
}

#[test]
fn help_covers_the_config_commands_in_both_languages() {
    for lang in ["en", "ja"] {
        let help = aism(&["--help", "--lang", lang], &[]).stdout;
        for token in [
            "config show",
            "config get language",
            "config set language",
            "config unset language",
            "AISM_LANG",
            "AISM_CONFIG_DIR",
        ] {
            assert!(help.contains(token), "{lang}: help lacks {token}");
        }
    }
}
