mod common;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use aism_core::{Block, Branch, Error, Role, SessionId, SessionSource, Timestamp, WarningCode};
use aism_source_antigravity::AntigravitySource;
use common::{TempDir, fixtures, row, set_mtime};

const ID1: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const ID2: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const ID3: &str = "aaaaaaaa-0000-4000-8000-000000000003";
const ID4: &str = "aaaaaaaa-0000-4000-8000-000000000004";
const ID5: &str = "aaaaaaaa-0000-4000-8000-000000000005";

fn source() -> AntigravitySource {
    AntigravitySource::new(fixtures())
}

fn ts(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

fn load(src: &AntigravitySource, id: &str) -> aism_core::Collected<aism_core::Session> {
    src.load(&SessionId(id.into())).unwrap()
}

#[test]
fn name_is_antigravity() {
    assert_eq!(source().name(), "antigravity");
}

#[test]
fn list_skips_subagents_and_empty_conversations_and_sorts_newest_first() {
    let listed = source().list().unwrap();
    let ids: Vec<_> = listed.value.iter().map(|s| s.id.0.as_str()).collect();
    assert_eq!(
        ids,
        [ID4, ID2, ID1],
        "newest first; ID3 is a subagent, ID5 is empty"
    );
}

#[test]
fn a_conversation_maps_to_messages() {
    let c = load(&source(), ID1);
    let m = &c.value.messages;
    assert_eq!(m.len(), 4, "user, assistant, tool results, assistant");
    assert_eq!(m[0].role, Role::User);
    assert_eq!(
        m[0].blocks,
        [Block::Text("Hello fixture\nsecond line".into())]
    );
    assert_eq!(m[0].timestamp, Some(ts("2026-02-01T00:00:00Z")));

    assert_eq!(m[1].role, Role::Assistant);
    assert_eq!(m[1].model.as_deref(), Some("model-x"));
    assert_eq!(m[1].blocks.len(), 4);
    assert_eq!(m[1].blocks[0], Block::Thinking("plan the work".into()));
    assert_eq!(m[1].blocks[1], Block::Text("Looking.".into()));
    assert_eq!(
        m[1].blocks[2],
        Block::ToolUse {
            id: "s1-0".into(),
            name: "read_file".into(),
            input: r#"{"Path":"/work/app/a.txt"}"#.into()
        }
    );
    assert!(
        matches!(&m[1].blocks[3], Block::ToolUse { id, name, .. } if id == "s1-1" && name == "run_command")
    );

    assert_eq!(m[2].role, Role::Tool);
    assert_eq!(
        m[2].blocks,
        [
            Block::ToolResult {
                tool_use_id: "s1-0".into(),
                content: "file body".into(),
                is_error: false
            },
            Block::ToolResult {
                tool_use_id: "s1-1".into(),
                content: "a.txt b.txt".into(),
                is_error: false
            },
        ]
    );
    assert_eq!(
        m[2].timestamp,
        Some(ts("2026-02-01T00:00:02Z")),
        "time of the first result"
    );
    assert_eq!(m[3].blocks, [Block::Text("Done.".into())]);
    assert!(m.iter().all(|x| x.branch == Branch::Active));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
}

#[test]
fn error_and_running_results() {
    let c = load(&source(), ID2);
    let tool = &c.value.messages[2];
    assert_eq!(tool.role, Role::Tool);
    assert_eq!(
        tool.blocks,
        [
            Block::ToolResult {
                tool_use_id: "s1-0".into(),
                content: "failed: exit 1".into(),
                is_error: true
            },
            Block::ToolResult {
                tool_use_id: "s1-1".into(),
                content: "partial output".into(),
                is_error: false
            },
        ]
    );
}

#[test]
fn an_error_result_without_content_uses_the_error_text() {
    let dir = TempDir::new();
    let data = [
        row(0, "USER_EXPLICIT", "USER_INPUT", "DONE", "2026-02-01T00:00:00Z", "go"),
        r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-02-01T00:00:01Z","tool_calls":[{"name":"t","args":{}}]}"#.into(),
        r#"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"ERROR","created_at":"2026-02-01T00:00:02Z","content":"","error":"boom"}"#.into(),
    ]
    .join("\n");
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    assert_eq!(
        c.value.messages[2].blocks,
        [Block::ToolResult {
            tool_use_id: "s1-0".into(),
            content: "boom".into(),
            is_error: true
        }]
    );
}

#[test]
fn tool_input_defaults_to_an_empty_object() {
    let dir = TempDir::new();
    let data = r#"{"step_index":0,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-02-01T00:00:01Z","tool_calls":[{"name":"t"},{"args":{"a":1}}]}"#;
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    assert_eq!(
        c.value.messages[0].blocks,
        [
            Block::ToolUse {
                id: "s0-0".into(),
                name: "t".into(),
                input: "{}".into()
            },
            Block::ToolUse {
                id: "s0-1".into(),
                name: "unknown".into(),
                input: r#"{"a":1}"#.into()
            },
        ]
    );
}

#[test]
fn unmatched_calls_and_orphan_results() {
    let dir = TempDir::new();
    let planner = |s: usize, n: usize| {
        let calls: Vec<String> = (0..n)
            .map(|i| format!(r#"{{"name":"t{i}","args":{{}}}}"#))
            .collect();
        format!(
            r#"{{"step_index":{s},"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-02-01T00:00:0{s}Z","tool_calls":[{}]}}"#,
            calls.join(",")
        )
    };
    let data = [
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "go",
        ),
        planner(1, 2),
        row(2, "MODEL", "GENERIC", "DONE", "2026-02-01T00:00:02Z", "r0"),
        row(
            3,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:03Z",
            "interrupt",
        ),
        row(
            4,
            "MODEL",
            "GENERIC",
            "DONE",
            "2026-02-01T00:00:04Z",
            "orphan",
        ),
    ]
    .join("\n");
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    let m = &c.value.messages;
    assert_eq!(m.len(), 5);
    assert_eq!(
        m[2].blocks,
        [Block::ToolResult {
            tool_use_id: "s1-0".into(),
            content: "r0".into(),
            is_error: false
        }]
    );
    assert_eq!(m[3].role, Role::User);
    assert_eq!(
        m[4].blocks,
        [Block::ToolResult {
            tool_use_id: String::new(),
            content: "orphan".into(),
            is_error: false
        }],
        "the call s1-1 never got a result, and a later result does not claim it"
    );
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
}

#[test]
fn separate_result_groups_stay_separate_messages() {
    let dir = TempDir::new();
    let call = |s: usize| {
        format!(
            r#"{{"step_index":{s},"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-02-01T00:00:0{s}Z","tool_calls":[{{"name":"t","args":{{}}}}]}}"#
        )
    };
    let data = [
        call(0),
        row(1, "MODEL", "GENERIC", "DONE", "2026-02-01T00:00:01Z", "a"),
        call(2),
        row(3, "MODEL", "GENERIC", "DONE", "2026-02-01T00:00:03Z", "b"),
    ]
    .join("\n");
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    let roles: Vec<_> = c.value.messages.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [Role::Assistant, Role::Tool, Role::Assistant, Role::Tool]
    );
}

#[test]
fn rows_without_content_make_no_empty_messages() {
    let dir = TempDir::new();
    let data = [
        row(0, "USER_EXPLICIT", "USER_INPUT", "DONE", "2026-02-01T00:00:00Z", ""),
        r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-02-01T00:00:01Z"}"#.into(),
        row(2, "USER_EXPLICIT", "USER_INPUT", "DONE", "2026-02-01T00:00:02Z", "real"),
    ]
    .join("\n");
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    assert_eq!(c.value.messages.len(), 1);
}

#[test]
fn subagent_conversations_are_hidden_from_the_list_but_can_be_loaded() {
    let c = load(&source(), ID3);
    assert_eq!(
        c.value.messages.len(),
        1,
        "the system message is not a message"
    );
    assert_eq!(
        c.value.messages[0].blocks,
        [Block::Text("Subagent answer".into())]
    );
}

#[test]
fn without_metadata_the_first_row_decides_if_it_is_a_subagent() {
    let dir = TempDir::new();
    dir.transcript(
        "sub",
        [
            row(
                0,
                "SYSTEM",
                "SYSTEM_MESSAGE",
                "DONE",
                "2026-02-01T00:00:00Z",
                "sys",
            ),
            row(
                1,
                "MODEL",
                "PLANNER_RESPONSE",
                "DONE",
                "2026-02-01T00:00:01Z",
                "x",
            ),
        ]
        .join("\n")
        .as_bytes(),
    );
    dir.transcript(
        "main",
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "hi",
        )
        .as_bytes(),
    );
    let ids: Vec<_> = AntigravitySource::new(dir.path())
        .list()
        .unwrap()
        .value
        .into_iter()
        .map(|s| s.id.0)
        .collect();
    assert_eq!(ids, ["main"]);
}

#[test]
fn metadata_overrides_the_first_row_heuristic() {
    let dir = TempDir::new();
    // The first row is a system message, but the metadata says it is not internal.
    dir.transcript(
        "a",
        [
            row(
                0,
                "SYSTEM",
                "SYSTEM_MESSAGE",
                "DONE",
                "2026-02-01T00:00:00Z",
                "sys",
            ),
            row(
                1,
                "MODEL",
                "PLANNER_RESPONSE",
                "DONE",
                "2026-02-01T00:00:01Z",
                "x",
            ),
        ]
        .join("\n")
        .as_bytes(),
    );
    dir.metadata(r#"{"conversations":{"a":{"is_internal":false}}}"#);
    assert_eq!(
        AntigravitySource::new(dir.path())
            .list()
            .unwrap()
            .value
            .len(),
        1
    );
}

#[test]
fn summary_title_workspace_and_counts() {
    let listed = source().list().unwrap().value;
    let by = |id: &str| listed.iter().find(|s| s.id.0 == id).unwrap();

    let s1 = by(ID1);
    assert_eq!(
        s1.title.as_deref(),
        Some("Fixture Title"),
        "metadata title wins"
    );
    assert_eq!(
        s1.cwd.as_deref(),
        Some("/work/my app"),
        "file URI is decoded"
    );
    assert_eq!(s1.message_count, Some(4), "NumSteps (99) is not used");
    assert_eq!(s1.started_at, Some(ts("2026-02-01T00:00:00Z")));
    assert_eq!(s1.updated_at, Some(ts("2026-02-01T00:00:04Z")));
    assert_eq!(s1.git_branch, None);

    let s2 = by(ID2);
    assert_eq!(
        s2.title.as_deref(),
        Some("Run two things"),
        "empty metadata title falls back to the first prompt line"
    );
    assert_eq!(s2.cwd, None);

    let s4 = by(ID4);
    assert_eq!(s4.title.as_deref(), Some("Fourth"), "no metadata entry");
}

#[test]
fn long_prompt_titles_are_cut() {
    let dir = TempDir::new();
    let long = "あ".repeat(200);
    dir.transcript(
        "x",
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            &long,
        )
        .as_bytes(),
    );
    let s = AntigravitySource::new(dir.path()).list().unwrap().value;
    assert_eq!(s[0].title.as_deref().unwrap().chars().count(), 80);
}

#[test]
fn workspace_uris_other_than_file_urls_are_ignored() {
    let dir = TempDir::new();
    dir.transcript(
        "x",
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "hi",
        )
        .as_bytes(),
    );
    dir.metadata(r#"{"conversations":{"x":{"is_internal":false,"summary":{"Title":"T","WorkspaceURIs":["vscode-remote://host/p"]}}}}"#);
    let s = AntigravitySource::new(dir.path()).list().unwrap().value;
    assert_eq!(s[0].cwd, None);
    dir.metadata(r#"{"conversations":{"x":{"is_internal":false,"summary":{"Title":"T","WorkspaceURIs":["file:///C:/Users/me/app"]}}}}"#);
    let s = AntigravitySource::new(dir.path()).list().unwrap().value;
    assert_eq!(
        s[0].cwd.as_deref(),
        Some("C:/Users/me/app"),
        "a drive letter keeps no leading slash"
    );
    dir.metadata(r#"{"conversations":{"x":{"is_internal":false,"summary":{"WorkspaceURIs":["file:///bad%ZZpath"]}}}}"#);
    let s = AntigravitySource::new(dir.path()).list().unwrap().value;
    assert_eq!(s[0].cwd, None, "invalid percent-encoding is ignored");
}

#[test]
fn unknown_kinds_broken_lines_and_bad_timestamps_warn() {
    let c = load(&source(), ID4);
    let m = &c.value.messages;
    assert_eq!(
        m.len(),
        2,
        "user and assistant; the mystery and system rows are skipped"
    );
    assert_eq!(m[1].timestamp, None, "an unreadable time becomes None");
    let by = |code| {
        c.warnings
            .iter()
            .filter(|w| w.code == code)
            .collect::<Vec<_>>()
    };
    let unknown = by(WarningCode::UnknownStepKind);
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0].args, ["MODEL", "MYSTERY"]);
    assert!(
        unknown[0].location.as_deref().unwrap().ends_with(":2"),
        "{:?}",
        unknown[0].location
    );
    let json = by(WarningCode::InvalidJsonLine);
    assert_eq!(json.len(), 1);
    assert!(json[0].location.as_deref().unwrap().ends_with(":3"));
    let time = by(WarningCode::InvalidTimestamp);
    assert_eq!(time.len(), 1);
    assert_eq!(time[0].args, ["yesterday"]);
}

#[test]
fn an_unknown_kind_warns_once_per_file() {
    let dir = TempDir::new();
    let mut rows = vec![row(
        0,
        "USER_EXPLICIT",
        "USER_INPUT",
        "DONE",
        "2026-02-01T00:00:00Z",
        "hi",
    )];
    for i in 1..=5 {
        rows.push(row(
            i,
            "MODEL",
            "MYSTERY",
            "DONE",
            "2026-02-01T00:00:01Z",
            "?",
        ));
    }
    rows.push(row(
        6,
        "MODEL",
        "OTHER",
        "DONE",
        "2026-02-01T00:00:01Z",
        "?",
    ));
    dir.transcript("x", rows.join("\n").as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    let kinds: Vec<_> = c
        .warnings
        .iter()
        .filter(|w| w.code == WarningCode::UnknownStepKind)
        .map(|w| w.args.join("/"))
        .collect();
    assert_eq!(kinds, ["MODEL/MYSTERY", "MODEL/OTHER"]);
}

#[test]
fn rows_missing_required_keys_are_skipped_with_a_warning() {
    let dir = TempDir::new();
    let data = format!(
        "{}\n{}\n",
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "ok"
        ),
        r#"{"step_index":1,"content":"no source or type"}"#
    );
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    assert_eq!(c.value.messages.len(), 1);
    assert_eq!(c.warnings.len(), 1);
    assert_eq!(c.warnings[0].code, WarningCode::InvalidJsonLine);
}

#[test]
fn nul_lines_lossy_utf8_and_a_partial_last_line() {
    let dir = TempDir::new();
    let mut data = Vec::new();
    data.extend_from_slice(
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "ok",
        )
        .as_bytes(),
    );
    data.extend_from_slice(b"\n");
    data.extend_from_slice(&[0u8; 32]);
    data.extend_from_slice(b"\n");
    data.extend_from_slice(&[0u8; 8]);
    data.extend_from_slice(b"\n\n   \n");
    data.extend_from_slice(br#"{"step_index":1,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-02-01T00:00:01Z","content":"bad "#);
    data.push(0xff);
    data.extend_from_slice(br#" byte"}"#);
    data.extend_from_slice(b"\n{\"step_index\":2,\"sour");
    dir.transcript("x", &data);
    let c = load(&AntigravitySource::new(dir.path()), "x");
    assert_eq!(c.value.messages.len(), 2);
    match &c.value.messages[1].blocks[0] {
        Block::Text(t) => assert!(t.contains('\u{fffd}'), "{t:?}"),
        other => panic!("{other:?}"),
    }
    let count = |code| c.warnings.iter().filter(|w| w.code == code).count();
    assert_eq!(count(WarningCode::NulLines), 1);
    assert_eq!(
        c.warnings
            .iter()
            .find(|w| w.code == WarningCode::NulLines)
            .unwrap()
            .args,
        ["2"]
    );
    assert_eq!(count(WarningCode::LossyUtf8), 1);
    assert_eq!(
        count(WarningCode::InvalidJsonLine),
        1,
        "the partial last line"
    );
}

#[test]
fn warnings_per_file_are_capped() {
    let dir = TempDir::new();
    let mut data = row(
        0,
        "USER_EXPLICIT",
        "USER_INPUT",
        "DONE",
        "2026-02-01T00:00:00Z",
        "ok",
    );
    for _ in 0..25 {
        data.push_str("\nnot json");
    }
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    assert_eq!(c.warnings.len(), 21, "20 individual + 1 summary");
    let last = c.warnings.last().unwrap();
    assert_eq!(last.code, WarningCode::MoreBrokenLines);
    assert_eq!(last.args, ["5"]);
}

#[test]
fn step_indexes_are_not_required_to_be_consecutive() {
    let dir = TempDir::new();
    let data = [
        row(
            7,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "first",
        ),
        row(
            3,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:01Z",
            "second",
        ),
    ]
    .join("\n");
    dir.transcript("x", data.as_bytes());
    let c = load(&AntigravitySource::new(dir.path()), "x");
    let texts: Vec<_> = c
        .value
        .messages
        .iter()
        .map(|m| m.blocks[0].clone())
        .collect();
    assert_eq!(
        texts,
        [Block::Text("first".into()), Block::Text("second".into())],
        "file order wins"
    );
}

#[test]
fn empty_conversation_loads_but_is_not_listed() {
    let src = source();
    assert!(load(&src, ID5).value.messages.is_empty());
    assert!(!src.list().unwrap().value.iter().any(|s| s.id.0 == ID5));
}

#[test]
fn missing_root_gives_an_empty_list_with_a_warning() {
    let src = AntigravitySource::new(PathBuf::from("/definitely/not/here"));
    let listed = src.list().unwrap();
    assert!(listed.value.is_empty());
    assert_eq!(listed.warnings.len(), 1);
    assert_eq!(listed.warnings[0].code, WarningCode::DirectoryNotFound);
    assert!(matches!(
        src.load(&SessionId("x".into())).unwrap_err(),
        Error::NotFound(_)
    ));
}

#[test]
fn a_root_without_conversations_is_not_an_error() {
    let dir = TempDir::new();
    let listed = AntigravitySource::new(dir.path()).list().unwrap();
    assert!(listed.value.is_empty());
    assert!(listed.warnings.is_empty());
}

#[test]
fn unsafe_and_unknown_ids_are_not_found() {
    let src = source();
    for id in [
        "",
        "..",
        ".",
        "../x",
        "a/b",
        "a\\b",
        "a\0b",
        "nope",
        "aaaaaaaa-0000-4000-8000-00000000000",
    ] {
        assert!(
            matches!(
                src.load(&SessionId(id.into())).unwrap_err(),
                Error::NotFound(_)
            ),
            "{id:?}"
        );
    }
}

#[test]
fn a_broken_metadata_file_is_a_warning_not_a_failure() {
    let dir = TempDir::new();
    dir.transcript(
        "x",
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "hi",
        )
        .as_bytes(),
    );
    dir.metadata("{broken");
    let listed = AntigravitySource::new(dir.path()).list().unwrap();
    assert_eq!(listed.value.len(), 1);
    assert_eq!(listed.value[0].title.as_deref(), Some("hi"));
    assert_eq!(listed.warnings.len(), 1);
    assert_eq!(listed.warnings[0].code, WarningCode::InvalidJsonLine);
    assert!(
        listed.warnings[0]
            .location
            .as_deref()
            .unwrap()
            .contains("conversation_metadata.json")
    );
}

#[test]
fn updated_at_falls_back_to_the_file_time() {
    let dir = TempDir::new();
    let p = dir.transcript(
        "x",
        row(0, "USER_EXPLICIT", "USER_INPUT", "DONE", "later", "hi").as_bytes(),
    );
    set_mtime(&p, UNIX_EPOCH + Duration::from_secs(1_000));
    let s = &AntigravitySource::new(dir.path()).list().unwrap().value[0];
    assert_eq!(s.updated_at, Some(Timestamp::from_unix_millis(1_000_000)));
    assert_eq!(s.started_at, None);
}

#[test]
fn from_dirs_uses_the_home_directory() {
    let home = PathBuf::from("/home/someone");
    let c = AntigravitySource::from_dirs(Some(home.clone())).unwrap();
    assert_eq!(c.value.root(), home.join(".gemini").join("antigravity-cli"));
    assert!(AntigravitySource::from_dirs(None).is_err());
}

#[test]
fn reading_does_not_change_the_files() {
    let dir = TempDir::new();
    let p = dir.transcript(
        "x",
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "hi",
        )
        .as_bytes(),
    );
    let before = (
        fs::read(&p).unwrap(),
        fs::metadata(&p).unwrap().modified().unwrap(),
    );
    let src = AntigravitySource::new(dir.path());
    src.list().unwrap();
    src.load(&SessionId("x".into())).unwrap();
    let after = (
        fs::read(&p).unwrap(),
        fs::metadata(&p).unwrap().modified().unwrap(),
    );
    assert_eq!(before, after);
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        1,
        "nothing new next to the data"
    );
}

#[test]
fn a_known_conversation_without_the_flag_is_not_a_subagent_even_if_it_starts_with_a_system_message()
{
    let dir = TempDir::new();
    dir.transcript(
        "a",
        [
            row(
                0,
                "SYSTEM",
                "SYSTEM_MESSAGE",
                "DONE",
                "2026-02-01T00:00:00Z",
                "sys",
            ),
            row(
                1,
                "USER_EXPLICIT",
                "USER_INPUT",
                "DONE",
                "2026-02-01T00:00:01Z",
                "hi",
            ),
        ]
        .join("\n")
        .as_bytes(),
    );
    dir.metadata(r#"{"conversations":{"a":{"summary":{"Title":"T"}}}}"#);
    assert_eq!(
        AntigravitySource::new(dir.path())
            .list()
            .unwrap()
            .value
            .len(),
        1
    );
}

#[test]
fn ids_that_climb_out_of_the_brain_directory_are_not_found_even_if_a_file_is_there() {
    let dir = TempDir::new();
    // <root>/outside/.system_generated/logs/transcript_full.jsonl exists, and
    // "../outside" would reach it through <root>/brain/../outside.
    let outside = dir
        .path()
        .join("outside")
        .join(".system_generated")
        .join("logs");
    fs::create_dir_all(&outside).unwrap();
    fs::write(
        outside.join("transcript_full.jsonl"),
        row(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "DONE",
            "2026-02-01T00:00:00Z",
            "secret",
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("brain")).unwrap();
    let src = AntigravitySource::new(dir.path());
    assert!(matches!(
        src.load(&SessionId("../outside".into())).unwrap_err(),
        Error::NotFound(_)
    ));
    assert!(src.list().unwrap().value.is_empty());
}
