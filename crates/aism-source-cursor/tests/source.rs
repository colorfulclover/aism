mod common;

use std::path::PathBuf;

use aism_core::{SessionId, SessionSource, WarningCode};
use aism_source_cursor::{CursorDirs, CursorSource, Os, default_dirs};
use common::*;
use serde_json::json;

const CLI_ID: &str = "cccccccc-0000-4000-8000-000000000001";
const GUI_ID: &str = "dddddddd-0000-4000-8000-000000000001";

fn source(t: &TempDir) -> CursorSource {
    CursorSource::new(CursorDirs {
        cli: t.cli_root(),
        app: t.app_root(),
    })
}

fn cli_conv(id: &str, created: i64) -> Cli {
    Cli::new(
        id,
        vec![user_query("from cli"), assistant(vec![text("a")], None)],
    )
    .meta(json!({"createdAt": created}))
}

fn gui_conv(gui: &Gui, id: &str, created: i64) {
    gui.conversation(
        id,
        json!({"createdAt": created}),
        vec![
            ("b1", user_bubble("from gui", None)),
            ("b2", assistant_bubble("a", None)),
        ],
    );
}

#[test]
fn both_stores_are_listed_together_newest_first() {
    let t = TempDir::new();
    cli_conv(CLI_ID, 1_800_000_000_000).write(&t.cli_root());
    let gui = Gui::new(&t.app_root());
    gui_conv(&gui, GUI_ID, 1_800_000_900_000);
    let listed = source(&t).list().unwrap();
    let ids: Vec<_> = listed.value.iter().map(|s| s.id.0.as_str()).collect();
    assert_eq!(ids, [GUI_ID, CLI_ID]);
    assert!(listed.warnings.is_empty());
}

#[test]
fn load_finds_a_session_in_either_store() {
    let t = TempDir::new();
    cli_conv(CLI_ID, 1).write(&t.cli_root());
    let gui = Gui::new(&t.app_root());
    gui_conv(&gui, GUI_ID, 1);
    let src = source(&t);
    assert_eq!(
        src.load(&SessionId(CLI_ID.into()))
            .unwrap()
            .value
            .messages
            .len(),
        2
    );
    assert_eq!(
        src.load(&SessionId(GUI_ID.into()))
            .unwrap()
            .value
            .messages
            .len(),
        2
    );
    assert!(matches!(
        src.load(&SessionId("nope".into())),
        Err(aism_core::Error::NotFound(_))
    ));
}

#[test]
fn one_missing_store_is_normal_and_silent() {
    let t = TempDir::new();
    cli_conv(CLI_ID, 1).write(&t.cli_root());
    let only_cli = source(&t).list().unwrap();
    assert_eq!(only_cli.value.len(), 1);
    assert!(only_cli.warnings.is_empty());

    let t2 = TempDir::new();
    gui_conv(&Gui::new(&t2.app_root()), GUI_ID, 1);
    let only_gui = source(&t2).list().unwrap();
    assert_eq!(only_gui.value.len(), 1);
    assert!(only_gui.warnings.is_empty());
}

#[test]
fn with_no_store_at_all_list_is_empty_with_one_warning() {
    let t = TempDir::new();
    let listed = source(&t).list().unwrap();
    assert!(listed.value.is_empty());
    assert_eq!(listed.warnings.len(), 1);
    assert_eq!(listed.warnings[0].code, WarningCode::DirectoryNotFound);
    assert!(matches!(
        source(&t).load(&SessionId(CLI_ID.into())),
        Err(aism_core::Error::NotFound(_))
    ));
}

#[test]
fn an_id_in_both_stores_is_listed_once_from_the_cli_store() {
    let t = TempDir::new();
    cli_conv(CLI_ID, 1).write(&t.cli_root());
    let gui = Gui::new(&t.app_root());
    gui_conv(&gui, CLI_ID, 2);
    let src = source(&t);
    let listed = src.list().unwrap();
    assert_eq!(listed.value.len(), 1);
    assert_eq!(listed.value[0].title.as_deref(), Some("from cli"));
    assert_eq!(listed.warnings.len(), 1);
    assert_eq!(listed.warnings[0].code, WarningCode::DuplicateSessionId);
    assert_eq!(listed.warnings[0].args[0], CLI_ID);
    let loaded = src.load(&SessionId(CLI_ID.into())).unwrap();
    assert_eq!(loaded.value.summary.title.as_deref(), Some("from cli"));
}

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |k| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| v.to_string())
    }
}

#[test]
fn default_directories_follow_the_operating_system() {
    let home = Some(PathBuf::from("/h"));
    let mac = default_dirs(Os::MacOs, home.clone(), &env(&[])).unwrap();
    assert_eq!(mac.cli, PathBuf::from("/h/.cursor"));
    assert_eq!(
        mac.app,
        PathBuf::from("/h/Library/Application Support/Cursor")
    );

    let linux = default_dirs(Os::Linux, home.clone(), &env(&[])).unwrap();
    assert_eq!(linux.app, PathBuf::from("/h/.config/Cursor"));
    let xdg = default_dirs(
        Os::Linux,
        home.clone(),
        &env(&[("XDG_CONFIG_HOME", "/x/cfg")]),
    )
    .unwrap();
    assert_eq!(xdg.app, PathBuf::from("/x/cfg/Cursor"));
    let empty = default_dirs(Os::Linux, home.clone(), &env(&[("XDG_CONFIG_HOME", "")])).unwrap();
    assert_eq!(
        empty.app,
        PathBuf::from("/h/.config/Cursor"),
        "an empty variable is ignored"
    );
    let relative =
        default_dirs(Os::Linux, home.clone(), &env(&[("XDG_CONFIG_HOME", "rel")])).unwrap();
    assert_eq!(
        relative.app,
        PathBuf::from("/h/.config/Cursor"),
        "a relative path is ignored"
    );

    let win = default_dirs(
        Os::Windows,
        Some(PathBuf::from("C:\\Users\\u")),
        &env(&[("APPDATA", "C:\\Users\\u\\AppData\\Roaming")]),
    )
    .unwrap();
    assert_eq!(
        win.app,
        PathBuf::from("C:\\Users\\u\\AppData\\Roaming").join("Cursor")
    );
    assert_eq!(win.cli, PathBuf::from("C:\\Users\\u").join(".cursor"));
    let win2 = default_dirs(Os::Windows, Some(PathBuf::from("C:\\Users\\u")), &env(&[])).unwrap();
    assert_eq!(
        win2.app,
        PathBuf::from("C:\\Users\\u")
            .join("AppData")
            .join("Roaming")
            .join("Cursor")
    );
}

#[test]
fn default_directories_need_a_home() {
    assert!(default_dirs(Os::Linux, None, &env(&[])).is_err());
}
