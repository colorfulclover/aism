mod common;

use aism_core::{Block, Role, SessionId, SessionSource, Timestamp, WarningCode};
use aism_source_cursor::{CursorDirs, CursorSource};
use common::*;
use serde_json::json;

const C1: &str = "dddddddd-0000-4000-8000-000000000001";
const C2: &str = "dddddddd-0000-4000-8000-000000000002";
const C3: &str = "dddddddd-0000-4000-8000-000000000003";

fn source(t: &TempDir) -> CursorSource {
    CursorSource::new(CursorDirs {
        cli: t.cli_root(),
        app: t.app_root(),
    })
}

fn load(src: &CursorSource, id: &str) -> aism_core::Collected<aism_core::Session> {
    src.load(&SessionId(id.into())).unwrap()
}

fn ts(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

fn tool_bubble(name: &str, status: &str, extra: serde_json::Value) -> serde_json::Value {
    let mut td = json!({"name": name, "toolCallId": format!("tc-{name}"), "status": status});
    for (k, v) in extra.as_object().unwrap() {
        td[k] = v.clone();
    }
    json!({"_v": 3, "type": 2, "createdAt": "2026-02-01T00:00:03Z", "toolFormerData": td})
}

#[test]
fn a_composer_maps_to_messages_with_calls_and_results_together() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({}),
        vec![
            ("b1", user_bubble("Hello fixture\nsecond line", Some("2026-02-01T00:00:00Z"))),
            (
                "b2",
                json!({"_v": 3, "type": 2, "createdAt": "2026-02-01T00:00:01Z",
                       "thinking": {"text": "ignored shape"}, "text": ""}),
            ),
            (
                "b3",
                json!({"_v": 3, "type": 2, "createdAt": "2026-02-01T00:00:02Z",
                       "thinking": "plan the work", "text": "I will read it"}),
            ),
            (
                "b4",
                tool_bubble(
                    "read_file_v2",
                    "completed",
                    json!({"rawArgs": r#"{"path":"a.txt"}"#, "params": "{\"unused\":1}", "result": "file body"}),
                ),
            ),
            ("b5", assistant_bubble("Done", Some("2026-02-01T00:00:04Z"))),
        ],
    );
    let c = load(&source(&t), C1);
    let m = &c.value.messages;
    assert!(
        c.warnings.is_empty(),
        "a thinking value that is not a string is ignored: {:?}",
        c.warnings
    );
    assert_eq!(m[0].role, Role::User);
    assert_eq!(
        m[0].blocks,
        [Block::Text("Hello fixture\nsecond line".into())]
    );
    assert_eq!(m[0].timestamp, Some(ts("2026-02-01T00:00:00Z")));

    assert_eq!(m[1].role, Role::Assistant);
    assert_eq!(
        m[1].blocks,
        [
            Block::Thinking("plan the work".into()),
            Block::Text("I will read it".into())
        ]
    );
    assert_eq!(m[1].timestamp, Some(ts("2026-02-01T00:00:02Z")));

    assert_eq!(m[2].role, Role::Assistant);
    assert_eq!(
        m[2].blocks,
        [Block::ToolUse {
            id: "tc-read_file_v2".into(),
            name: "read_file_v2".into(),
            input: r#"{"path":"a.txt"}"#.into()
        }]
    );
    assert_eq!(m[3].role, Role::Tool);
    assert_eq!(
        m[3].blocks,
        [Block::ToolResult {
            tool_use_id: "tc-read_file_v2".into(),
            content: "file body".into(),
            is_error: false
        }]
    );
    assert_eq!(
        m[3].timestamp,
        Some(ts("2026-02-01T00:00:03Z")),
        "the result keeps the call's time"
    );
    assert_eq!(m[4].blocks, [Block::Text("Done".into())]);
    assert_eq!(m.len(), 5);
}

#[test]
fn tool_status_and_error_decide_the_result() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({}),
        vec![
            ("b0", user_bubble("go", None)),
            (
                "b1",
                tool_bubble(
                    "a",
                    "error",
                    json!({"error": "denied", "params": r#"{"x":1}"#}),
                ),
            ),
            (
                "b2",
                tool_bubble(
                    "b",
                    "cancelled",
                    json!({"result": "partial", "rawArgs": "{}"}),
                ),
            ),
            ("b3", tool_bubble("c", "loading", json!({}))),
            (
                "b4",
                tool_bubble(
                    "d",
                    "completed",
                    json!({"result": "ok", "error": "late warning"}),
                ),
            ),
            (
                "b5",
                tool_bubble("e", "error", json!({"result": "failed output"})),
            ),
        ],
    );
    let m = load(&source(&t), C1).value.messages;
    let results: Vec<_> = m
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.clone())
        .collect();
    assert_eq!(
        results,
        [
            Block::ToolResult {
                tool_use_id: "tc-a".into(),
                content: "denied".into(),
                is_error: true
            },
            Block::ToolResult {
                tool_use_id: "tc-b".into(),
                content: "partial".into(),
                is_error: false
            },
            Block::ToolResult {
                tool_use_id: "tc-d".into(),
                content: "ok".into(),
                is_error: true
            },
            Block::ToolResult {
                tool_use_id: "tc-e".into(),
                content: "failed output".into(),
                is_error: true
            },
        ],
        "no result and no error: no result block; params are the input when rawArgs is missing"
    );
    let uses: Vec<_> = m
        .iter()
        .filter(|m| m.role == Role::Assistant)
        .flat_map(|m| m.blocks.clone())
        .collect();
    assert_eq!(uses.len(), 5, "every call is kept");
    assert!(matches!(&uses[0], Block::ToolUse { input, .. } if input == r#"{"x":1}"#));
    assert!(matches!(&uses[2], Block::ToolUse { input, .. } if input == "{}"));
}

#[test]
fn times_that_are_missing_or_unreadable_become_none() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({}),
        vec![
            ("b1", user_bubble("no time", None)),
            ("b2", assistant_bubble("bad time", Some("last tuesday"))),
        ],
    );
    let c = load(&source(&t), C1);
    assert_eq!(c.value.messages[0].timestamp, None);
    assert_eq!(c.value.messages[1].timestamp, None);
    assert_eq!(c.warnings.len(), 1);
    assert_eq!(c.warnings[0].code, WarningCode::InvalidTimestamp);
    assert_eq!(c.warnings[0].args, ["last tuesday"]);
}

#[test]
fn a_missing_or_broken_bubble_is_skipped_with_a_warning() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({"fullConversationHeadersOnly": [
            {"bubbleId": "b1", "type": 1}, {"bubbleId": "gone", "type": 2},
            {"bubbleId": "bad", "type": 2}, {"bubbleId": "b2", "type": 2}]}),
        vec![
            ("b1", user_bubble("hi", None)),
            ("b2", assistant_bubble("yo", None)),
        ],
    );
    gui.bubble(C1, "bad", json!("x"));
    gui.conn
        .execute(
            "UPDATE cursorDiskKV SET value = ?1 WHERE key = ?2",
            rusqlite::params![b"{broken".to_vec(), format!("bubbleId:{C1}:bad")],
        )
        .unwrap();
    let c = load(&source(&t), C1);
    assert_eq!(c.value.messages.len(), 2);
    let codes: Vec<_> = c.warnings.iter().map(|w| w.code).collect();
    assert_eq!(
        codes,
        [
            WarningCode::UnreadableMessage,
            WarningCode::UnreadableMessage
        ]
    );
}

#[test]
fn unknown_bubble_types_warn_once() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({}),
        vec![
            ("b1", user_bubble("hi", None)),
            ("b2", json!({"_v": 3, "type": 7, "text": "x"})),
            ("b3", json!({"_v": 3, "type": 7, "text": "y"})),
            ("b4", assistant_bubble("ok", None)),
        ],
    );
    let c = load(&source(&t), C1);
    assert_eq!(c.value.messages.len(), 2);
    assert_eq!(c.warnings.len(), 1);
    assert_eq!(c.warnings[0].code, WarningCode::UnknownStepKind);
    assert_eq!(c.warnings[0].args, ["cursor-gui", "7"]);
}

#[test]
fn empty_bubbles_are_skipped() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({}),
        vec![
            ("b1", user_bubble("   ", None)),
            ("b2", user_bubble("real", None)),
            ("b3", json!({"_v": 3, "type": 2})),
        ],
    );
    assert_eq!(load(&source(&t), C1).value.messages.len(), 1);
}

#[test]
fn composers_without_messages_and_subagents_are_not_listed() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({}),
        vec![
            ("b1", user_bubble("main", None)),
            ("b2", assistant_bubble("a", None)),
        ],
    );
    gui.conversation(
        C2,
        json!({"subagentInfo": {"parent": "x"}}),
        vec![("s1", user_bubble("child", None))],
    );
    gui.composer(
        C3,
        json!({"_v": 16, "composerId": C3, "createdAt": 1_800_000_000_000_i64,
                            "fullConversationHeadersOnly": []}),
    );
    gui.composer(
        "eeeeeeee-0000-4000-8000-000000000009",
        json!({"composerId": "x", "createdAt": 1}),
    );
    let src = source(&t);
    let listed = src.list().unwrap();
    let ids: Vec<_> = listed.value.iter().map(|s| s.id.0.as_str()).collect();
    assert_eq!(ids, [C1]);
    assert!(listed.warnings.is_empty(), "{:?}", listed.warnings);
    assert_eq!(
        load(&src, C2).value.messages.len(),
        1,
        "load still returns a subagent"
    );
    assert!(load(&src, C3).value.messages.is_empty());
}

#[test]
fn a_null_subagent_info_is_not_a_subagent() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({"subagentInfo": null}),
        vec![("b1", user_bubble("x", None))],
    );
    assert_eq!(source(&t).list().unwrap().value.len(), 1);
}

#[test]
fn the_summary_follows_the_documented_priorities() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(
        C1,
        json!({"name": "Named composer", "createdAt": 1_800_000_000_000_i64, "lastUpdatedAt": 1_800_000_700_000_i64}),
        vec![("b1", user_bubble("prompt line\nmore", Some("2026-02-01T00:00:00Z")))],
    );
    gui.header(C1, "ws1");
    gui.workspace_json("ws1", r#"{"folder":"file:///work/my%20project"}"#);
    gui.conversation(
        C2,
        json!({"name": "", "subtitle": "ignored", "createdAt": 1_800_000_000_000_i64}),
        vec![
            (
                "b1",
                user_bubble("title from prompt\nmore", Some("2026-03-01T00:00:00Z")),
            ),
            ("b2", assistant_bubble("a", Some("2026-03-01T00:05:00Z"))),
        ],
    );
    gui.header(C2, "ws2");
    gui.workspace_json(
        "ws2",
        r#"{"folder":"vscode-remote://wsl+distro/home/me/proj"}"#,
    );
    let src = source(&t);

    let s1 = load(&src, C1).value.summary;
    assert_eq!(s1.title.as_deref(), Some("Named composer"));
    assert_eq!(s1.cwd.as_deref(), Some("/work/my project"));
    assert_eq!(
        s1.started_at,
        Some(Timestamp::from_unix_millis(1_800_000_000_000))
    );
    assert_eq!(
        s1.updated_at,
        Some(Timestamp::from_unix_millis(1_800_000_700_000))
    );
    assert_eq!(s1.message_count, Some(1));

    let s2 = load(&src, C2).value.summary;
    assert_eq!(s2.title.as_deref(), Some("title from prompt"));
    assert_eq!(s2.cwd, None, "only file:// folders give a path");
    assert_eq!(
        s2.updated_at,
        Some(ts("2026-03-01T00:05:00Z")),
        "last message time when lastUpdatedAt is absent"
    );
}

#[test]
fn a_workspace_id_cannot_leave_the_workspace_storage_directory() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(C1, json!({}), vec![("b1", user_bubble("x", None))]);
    gui.header(C1, "../globalStorage");
    // `workspaceStorage/../globalStorage` resolves to `User/globalStorage`.
    std::fs::create_dir_all(t.app_root().join("User").join("workspaceStorage")).unwrap();
    std::fs::write(
        t.app_root()
            .join("User")
            .join("globalStorage")
            .join("workspace.json"),
        r#"{"folder":"file:///leak"}"#,
    )
    .unwrap();
    assert_eq!(load(&source(&t), C1).value.summary.cwd, None);
}

#[test]
fn missing_header_tables_and_workspace_files_leave_cwd_empty() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(C1, json!({}), vec![("b1", user_bubble("x", None))]);
    gui.conn
        .execute_batch("DROP TABLE composerHeaders")
        .unwrap();
    let src = source(&t);
    assert_eq!(load(&src, C1).value.summary.cwd, None);
    assert_eq!(src.list().unwrap().value.len(), 1);
}

#[test]
fn ids_cannot_escape_the_key_space() {
    let t = TempDir::new();
    let gui = Gui::new(&t.app_root());
    gui.conversation(C1, json!({}), vec![("b1", user_bubble("x", None))]);
    let src = source(&t);
    for bad in [
        "../x",
        "a/b",
        "",
        "a:b",
        "%",
        "dddddddd-0000-4000-8000-0000000000%",
    ] {
        assert!(
            matches!(
                src.load(&SessionId(bad.into())),
                Err(aism_core::Error::NotFound(_))
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn a_database_that_is_not_sqlite_is_one_unreadable_store() {
    let t = TempDir::new();
    let dir = t.app_root().join("User").join("globalStorage");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("state.vscdb"),
        b"this is not a database at all, just text",
    )
    .unwrap();
    let src = source(&t);
    let listed = src.list().unwrap();
    assert!(listed.value.is_empty());
    assert_eq!(listed.warnings.len(), 1);
    assert_eq!(listed.warnings[0].code, WarningCode::SessionUnreadable);
}
