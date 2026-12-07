mod common;

use aism_core::{Block, Role, SessionId, SessionSource, Timestamp, WarningCode};
use aism_source_cursor::{CursorDirs, CursorSource};
use common::*;
use serde_json::json;

const ID1: &str = "cccccccc-0000-4000-8000-000000000001";
const ID2: &str = "cccccccc-0000-4000-8000-000000000002";

fn source(t: &TempDir) -> CursorSource {
    CursorSource::new(CursorDirs {
        cli: t.cli_root(),
        app: t.app_root(),
    })
}

fn load(src: &CursorSource, id: &str) -> aism_core::Collected<aism_core::Session> {
    src.load(&SessionId(id.into())).unwrap()
}

fn full_conversation() -> Vec<serde_json::Value> {
    vec![
        sys("system prompt"),
        user_query("Hello fixture\nsecond line"),
        assistant(
            vec![
                reasoning("plan the work"),
                json!({"type": "redacted-reasoning"}),
                text("I will read it"),
                tool_call("call-1", "Read", json!({"path": "a.txt"})),
                tool_call("call-2", "Shell", json!({"command": "ls"})),
            ],
            Some("model-x"),
        ),
        tool_msg(
            vec![tool_result("call-1", "Read", json!("file body"))],
            None,
        ),
        tool_msg(
            vec![tool_result(
                "call-2",
                "Shell",
                json!({"stdout": "boom", "code": 1}),
            )],
            Some(true),
        ),
        assistant(vec![text("Done")], None),
    ]
}

#[test]
fn name_is_cursor() {
    assert_eq!(source(&TempDir::new()).name(), "cursor");
}

#[test]
fn a_conversation_maps_to_messages() {
    let t = TempDir::new();
    Cli::new(ID1, full_conversation()).write(&t.cli_root());
    let c = load(&source(&t), ID1);
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let m = &c.value.messages;
    assert_eq!(
        m.len(),
        4,
        "user, assistant, merged tool results, assistant"
    );

    assert_eq!(m[0].role, Role::User);
    assert_eq!(
        m[0].blocks,
        [Block::Text("Hello fixture\nsecond line".into())]
    );
    assert_eq!(
        m[0].timestamp, None,
        "the CLI store has no per-message time"
    );

    assert_eq!(m[1].role, Role::Assistant);
    assert_eq!(m[1].model.as_deref(), Some("model-x"));
    assert_eq!(
        m[1].blocks,
        [
            Block::Thinking("plan the work".into()),
            Block::Text("I will read it".into()),
            Block::ToolUse {
                id: "call-1".into(),
                name: "Read".into(),
                input: r#"{"path":"a.txt"}"#.into()
            },
            Block::ToolUse {
                id: "call-2".into(),
                name: "Shell".into(),
                input: r#"{"command":"ls"}"#.into()
            },
        ],
        "redacted reasoning is dropped"
    );

    assert_eq!(m[2].role, Role::Tool);
    assert_eq!(
        m[2].blocks,
        [
            Block::ToolResult {
                tool_use_id: "call-1".into(),
                content: "file body".into(),
                is_error: false
            },
            Block::ToolResult {
                tool_use_id: "call-2".into(),
                content: r#"{"code":1,"stdout":"boom"}"#.into(),
                is_error: true
            },
        ]
    );

    assert_eq!(
        m[3].model.as_deref(),
        Some("model-meta"),
        "falls back to the last used model"
    );
}

#[test]
fn user_messages_without_a_query_tag_are_cursor_context_and_dropped() {
    let t = TempDir::new();
    let msgs = vec![
        json!({"role": "user", "content": "<user_info>os and shell</user_info>"}),
        json!({"role": "user", "content": "<user_query>plain string form</user_query>"}),
        user_blocks(&["<manually_attached_skills>x</manually_attached_skills>"]),
        user_blocks(&[
            "<user_query>one</user_query>",
            "<user_query>two</user_query>",
        ]),
        assistant(vec![text("ok")], None),
    ];
    Cli::new(ID1, msgs).write(&t.cli_root());
    let m = load(&source(&t), ID1).value.messages;
    let texts: Vec<_> = m
        .iter()
        .filter(|m| m.role == Role::User)
        .map(|m| m.blocks.clone())
        .collect();
    assert_eq!(
        texts,
        [
            vec![Block::Text("plain string form".into())],
            vec![Block::Text("one\n\ntwo".into())],
        ]
    );
}

#[test]
fn a_tool_message_that_does_not_follow_a_call_still_becomes_a_result() {
    let t = TempDir::new();
    let msgs = vec![
        user_query("hi"),
        tool_msg(vec![tool_result("orphan", "Read", json!(null))], None),
        assistant(vec![text("x")], None),
    ];
    Cli::new(ID1, msgs).write(&t.cli_root());
    let m = load(&source(&t), ID1).value.messages;
    assert_eq!(m[1].role, Role::Tool);
    assert_eq!(
        m[1].blocks,
        [Block::ToolResult {
            tool_use_id: "orphan".into(),
            content: String::new(),
            is_error: false
        }]
    );
}

#[test]
fn unknown_roles_and_block_types_warn_once_and_are_skipped() {
    let t = TempDir::new();
    let msgs = vec![
        user_query("hi"),
        json!({"role": "narrator", "content": "x"}),
        json!({"role": "narrator", "content": "y"}),
        assistant(
            vec![
                json!({"type": "hologram", "text": "z"}),
                json!({"type": "hologram", "text": "again"}),
                text("kept"),
            ],
            None,
        ),
        json!({"content": "no role"}),
    ];
    Cli::new(ID1, msgs).write(&t.cli_root());
    let c = load(&source(&t), ID1);
    assert_eq!(c.value.messages.len(), 2);
    let kinds: Vec<_> = c
        .warnings
        .iter()
        .map(|w| (w.code, w.args.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            (
                WarningCode::UnknownStepKind,
                vec!["cursor-cli".to_string(), "narrator".to_string()]
            ),
            (WarningCode::UnknownBlockType, vec!["hologram".to_string()]),
            (
                WarningCode::UnknownStepKind,
                vec!["cursor-cli".to_string(), "<none>".to_string()]
            ),
        ]
    );
}

#[test]
fn only_blobs_reachable_from_the_root_are_read() {
    let t = TempDir::new();
    let mut c = Cli::new(
        ID1,
        vec![user_query("kept"), assistant(vec![text("a")], None)],
    );
    c.unreferenced = vec![user_query("stale"), assistant(vec![text("stale")], None)];
    c.write(&t.cli_root());
    let got = load(&source(&t), ID1);
    assert_eq!(got.value.messages.len(), 2);
    assert!(got.warnings.is_empty());
}

#[test]
fn a_missing_referenced_blob_is_one_warning_and_the_rest_is_kept() {
    let t = TempDir::new();
    let mut c = Cli::new(
        ID1,
        vec![user_query("kept"), assistant(vec![text("a")], None)],
    );
    c.dangling_refs = 2;
    c.write(&t.cli_root());
    let got = load(&source(&t), ID1);
    assert_eq!(got.value.messages.len(), 2);
    assert_eq!(got.warnings.len(), 2);
    assert!(
        got.warnings
            .iter()
            .all(|w| w.code == WarningCode::UnreadableMessage)
    );
}

#[test]
fn more_than_twenty_broken_references_are_summarized() {
    let t = TempDir::new();
    let mut c = Cli::new(ID1, vec![user_query("kept")]);
    c.dangling_refs = 25;
    c.write(&t.cli_root());
    let got = load(&source(&t), ID1);
    assert_eq!(got.warnings.len(), 21);
    assert_eq!(got.warnings[20].code, WarningCode::MoreBrokenLines);
    assert_eq!(got.warnings[20].args, ["5"]);
}

#[test]
fn a_blob_that_is_not_json_is_skipped_with_a_warning() {
    let t = TempDir::new();
    let (db, _) = Cli::new(ID1, vec![user_query("kept")]).write(&t.cli_root());
    // Point a second reference at a blob holding text that is not JSON.
    let c = rusqlite::Connection::open(&db).unwrap();
    let bad = format!("{:064x}", 0xbad);
    c.execute(
        "INSERT INTO blobs VALUES (?1, ?2)",
        rusqlite::params![bad, b"{not json".to_vec()],
    )
    .unwrap();
    let (root_id, root): (String, Vec<u8>) = c
        .query_row(
            "SELECT id, data FROM blobs WHERE data NOT LIKE '{%' ORDER BY rowid DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let mut patched = root.clone();
    let mut f = vec![0x0a, 32];
    f.extend((0..32).map(|i| u8::from_str_radix(&bad[i * 2..i * 2 + 2], 16).unwrap()));
    patched.extend(f);
    c.execute(
        "UPDATE blobs SET data = ?1 WHERE id = ?2",
        rusqlite::params![patched, root_id],
    )
    .unwrap();
    drop(c);
    let got = load(&source(&t), ID1);
    assert_eq!(got.value.messages.len(), 1);
    assert_eq!(got.warnings.len(), 1);
    assert_eq!(got.warnings[0].code, WarningCode::InvalidJsonLine);
}

#[test]
fn a_root_that_is_not_protobuf_makes_the_session_unreadable() {
    let t = TempDir::new();
    let mut c = Cli::new(ID1, vec![user_query("x")]);
    c.broken_root = true;
    c.write(&t.cli_root());
    Cli::new(
        ID2,
        vec![user_query("fine"), assistant(vec![text("a")], None)],
    )
    .write(&t.cli_root());
    let src = source(&t);
    let listed = src.list().unwrap();
    let ids: Vec<_> = listed.value.iter().map(|s| s.id.0.as_str()).collect();
    assert_eq!(ids, [ID2]);
    assert!(
        listed
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::SessionUnreadable)
    );
    assert!(src.load(&SessionId(ID1.into())).is_err());
}

#[test]
fn stores_without_a_blobs_table_are_not_conversations() {
    let t = TempDir::new();
    empty_cli_store(&t.cli_root(), ID1);
    Cli::new(ID2, vec![user_query("x"), assistant(vec![text("a")], None)]).write(&t.cli_root());
    let listed = source(&t).list().unwrap();
    assert_eq!(listed.value.len(), 1);
    assert!(listed.warnings.is_empty(), "{:?}", listed.warnings);
    assert!(matches!(
        source(&t).load(&SessionId(ID1.into())),
        Err(aism_core::Error::NotFound(_))
    ));
}

#[test]
fn empty_conversations_are_left_out_of_the_list_but_load_returns_them() {
    let t = TempDir::new();
    Cli::new(ID1, vec![sys("only a system prompt")]).write(&t.cli_root());
    let src = source(&t);
    assert!(src.list().unwrap().value.is_empty());
    assert!(load(&src, ID1).value.messages.is_empty());
}

#[test]
fn ids_cannot_escape_the_chats_directory() {
    let t = TempDir::new();
    Cli::new(ID1, vec![user_query("x")]).write(&t.cli_root());
    let src = source(&t);
    for bad in ["../x", "a/b", "", "a\0b", "..", "chats"] {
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
fn the_summary_follows_the_documented_priorities() {
    let t = TempDir::new();
    let msgs = || {
        vec![
            user_query("first line of the prompt\nmore"),
            assistant(vec![text("a")], None),
        ]
    };
    // 1. meta.name wins.
    let mut a = Cli::new(ID1, msgs()).meta(json!({"name": "Named in meta"}));
    a.meta_json = Some(
        json!({"title": "From meta.json", "cwd": "/work/one", "updatedAtMs": 1_800_000_500_000_i64}),
    );
    a.write(&t.cli_root());
    // 2. meta.json title when meta.name is empty.
    let mut b = Cli::new(ID2, msgs());
    b.hash = "bbbb".into();
    b.meta_json = Some(json!({"title": "From meta.json"}));
    b.write(&t.cli_root());
    // 3. the first prompt line.
    let mut c = Cli::new("cccccccc-0000-4000-8000-000000000003", msgs());
    c.hash = "cccc".into();
    c.write(&t.cli_root());

    let src = source(&t);
    let s1 = load(&src, ID1).value.summary;
    assert_eq!(s1.title.as_deref(), Some("Named in meta"));
    assert_eq!(s1.cwd.as_deref(), Some("/work/one"));
    assert_eq!(
        s1.started_at,
        Some(Timestamp::from_unix_millis(1_800_000_000_000))
    );
    assert_eq!(
        s1.updated_at,
        Some(Timestamp::from_unix_millis(1_800_000_500_000))
    );
    assert_eq!(s1.message_count, Some(2));
    assert_eq!(s1.git_branch, None);

    let s2 = load(&src, ID2).value.summary;
    assert_eq!(s2.title.as_deref(), Some("From meta.json"));
    assert_eq!(s2.cwd, None);
    assert!(
        s2.updated_at.is_some(),
        "falls back to the store's modification time"
    );

    let s3 = load(&src, "cccccccc-0000-4000-8000-000000000003")
        .value
        .summary;
    assert_eq!(s3.title.as_deref(), Some("first line of the prompt"));
}

#[test]
fn list_is_newest_first() {
    let t = TempDir::new();
    let msgs = || vec![user_query("x"), assistant(vec![text("a")], None)];
    let mut a = Cli::new(ID1, msgs());
    a.meta_json = Some(json!({"updatedAtMs": 1_800_000_000_000_i64}));
    a.write(&t.cli_root());
    let mut b = Cli::new(ID2, msgs());
    b.hash = "bbbb".into();
    b.meta_json = Some(json!({"updatedAtMs": 1_800_000_900_000_i64}));
    b.write(&t.cli_root());
    let ids: Vec<_> = source(&t)
        .list()
        .unwrap()
        .value
        .iter()
        .map(|s| s.id.0.clone())
        .collect();
    assert_eq!(ids, [ID2, ID1]);
}

#[test]
fn rows_that_exist_only_in_the_write_ahead_log_are_read() {
    let t = TempDir::new();
    let mut c = Cli::new(
        ID1,
        vec![
            user_query("only in the log"),
            assistant(vec![text("a")], None),
        ],
    );
    c.keep_wal = true;
    let (db, live) = c.write(&t.cli_root());
    let wal = {
        let mut s = db.as_os_str().to_owned();
        s.push("-wal");
        std::path::PathBuf::from(s)
    };
    assert!(std::fs::metadata(&wal).unwrap().len() > 0);
    let before = (std::fs::read(&db).unwrap(), std::fs::read(&wal).unwrap());
    let src = source(&t);
    let got = src.list().unwrap();
    assert_eq!(got.value.len(), 1, "{:?}", got.warnings);
    assert_eq!(load(&src, ID1).value.messages.len(), 2);
    assert!(got.warnings.is_empty());
    let after = (std::fs::read(&db).unwrap(), std::fs::read(&wal).unwrap());
    assert!(before == after, "the original files are untouched");
    drop(live);
}

#[test]
fn directories_with_unsafe_names_are_not_conversations() {
    let t = TempDir::new();
    let (db, _) =
        Cli::new(ID1, vec![user_query("x"), assistant(vec![text("a")], None)]).write(&t.cli_root());
    // The same store under a directory name that is not an id.
    let odd = t.cli_root().join("chats").join("0123").join("not an id");
    std::fs::create_dir_all(&odd).unwrap();
    std::fs::copy(&db, odd.join("store.db")).unwrap();
    let listed = source(&t).list().unwrap();
    assert_eq!(listed.value.len(), 1);
    assert_eq!(listed.value[0].id.0, ID1);
}
