mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aism_core::{Block, Branch, Error, Role, SessionId, SessionSource, Timestamp, WarningCode};
use aism_source_claude::ClaudeCodeSource;
use common::{TempDir, USER_ROW, fixtures, set_mtime};

const ID1: &str = "11111111-0000-4000-8000-000000000001";
const ID2: &str = "11111111-0000-4000-8000-000000000002";
const ID3: &str = "11111111-0000-4000-8000-000000000003";
const ID4: &str = "11111111-0000-4000-8000-000000000004";
const ID5: &str = "11111111-0000-4000-8000-000000000005";
const ID6: &str = "11111111-0000-4000-8000-000000000006";
const ID7: &str = "11111111-0000-4000-8000-000000000007";

fn source() -> ClaudeCodeSource {
    ClaudeCodeSource::new(fixtures())
}

fn load(id: &str) -> aism_core::Collected<aism_core::Session> {
    source().load(&SessionId(id.into())).unwrap()
}

fn ts(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

#[test]
fn list_is_newest_first_and_has_every_fixture() {
    let listed = source().list().unwrap();
    let ids: Vec<_> = listed.value.iter().map(|s| s.id.0.as_str()).collect();
    assert_eq!(ids, [ID7, ID6, ID5, ID4, ID3, ID2, ID1]);
    assert!(listed.warnings.iter().all(|w| !w.message.is_empty()));
}

#[test]
fn normal_session_has_text_messages_and_metadata() {
    let c = load(ID1);
    assert!(
        c.warnings.is_empty(),
        "unknown types must be ignored silently"
    );
    let s = c.value;
    assert_eq!(s.messages.len(), 2);
    assert_eq!(s.messages[0].role, Role::User);
    assert_eq!(s.messages[0].blocks, [Block::Text("Hello fixture".into())]);
    assert_eq!(s.messages[1].role, Role::Assistant);
    assert_eq!(s.messages[1].blocks, [Block::Text("Hi there".into())]);
    assert_eq!(s.messages[1].model.as_deref(), Some("model-x"));
    assert_eq!(
        s.messages[1].timestamp,
        Some(ts("2026-01-01T00:00:01.000Z"))
    );
    let sum = s.summary;
    assert_eq!(sum.title.as_deref(), Some("Greeting"));
    assert_eq!(sum.cwd.as_deref(), Some("/work/app"));
    assert_eq!(sum.git_branch.as_deref(), Some("main"));
    assert_eq!(sum.message_count, Some(2));
    assert_eq!(sum.started_at, Some(ts("2026-01-01T00:00:00.000Z")));
    assert_eq!(sum.updated_at, Some(ts("2026-01-01T00:00:01.000Z")));
}

#[test]
fn split_response_is_merged_and_empty_thinking_dropped() {
    let s = load(ID2).value;
    assert_eq!(s.messages.len(), 4);
    assert_eq!(
        s.messages[1].blocks,
        [
            Block::Thinking("plan".into()),
            Block::ToolUse {
                id: "t1".into(),
                name: "Read".into(),
                input: r#"{"file":"a.txt"}"#.into()
            }
        ]
    );
    assert_eq!(
        s.messages[1].timestamp,
        Some(ts("2026-01-02T00:00:01.000Z"))
    );
    assert_eq!(s.messages[2].role, Role::Tool);
    assert_eq!(
        s.messages[2].blocks,
        [Block::ToolResult {
            tool_use_id: "t1".into(),
            content: "file text".into(),
            is_error: false
        }]
    );
    assert_eq!(s.messages[3].blocks, [Block::Text("Done".into())]);
}

#[test]
fn parallel_tool_calls_keep_order_and_flatten_results() {
    let c = load(ID3);
    let s = c.value;
    assert_eq!(s.messages.len(), 5);
    assert_eq!(
        s.messages[1].blocks.len(),
        2,
        "two tool_use blocks, unknown block dropped"
    );
    assert_eq!(
        s.messages[2].blocks,
        [Block::ToolResult {
            tool_use_id: "t1".into(),
            content: "line one\n[image]\nline two".into(),
            is_error: false
        }]
    );
    assert!(matches!(
        &s.messages[3].blocks[0],
        Block::ToolResult { is_error: true, .. }
    ));
    let warnings: Vec<_> = c.warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("mystery_block"));
    assert_eq!(c.warnings[0].code, WarningCode::UnknownBlockType);
    assert_eq!(c.warnings[0].args, ["mystery_block"]);
}

#[test]
fn meta_and_sidechain_rows_are_excluded_and_missing_request_id_is_ok() {
    let s = load(ID4).value;
    assert_eq!(s.messages.len(), 2);
    assert_eq!(s.messages[0].blocks, [Block::Text("Real question".into())]);
    assert_eq!(
        s.messages[1].blocks,
        [Block::Text("No request id here".into())]
    );
    assert_eq!(s.messages[1].model.as_deref(), Some("<synthetic>"));
}

#[test]
fn title_priority_is_custom_then_ai_then_first_prompt() {
    assert_eq!(
        load(ID5).value.summary.title.as_deref(),
        Some("Custom Name")
    );
    assert_eq!(load(ID1).value.summary.title.as_deref(), Some("Greeting"));
    assert_eq!(
        load(ID6).value.summary.title.as_deref(),
        Some("Title from prompt")
    );
}

#[test]
fn abandoned_branch_is_marked_not_removed() {
    let c = load(ID7);
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let s = c.value;
    let branches: Vec<_> = s.messages.iter().map(|m| m.branch).collect();
    assert_eq!(
        branches,
        [
            Branch::Active,
            Branch::Abandoned,
            Branch::Active,
            Branch::Active
        ]
    );
    assert_eq!(s.messages[1].blocks, [Block::Text("Old answer".into())]);
    let active: Vec<_> = s.active_messages().map(|m| m.blocks.clone()).collect();
    assert_eq!(
        active,
        [
            vec![Block::Text("Question".into())],
            vec![Block::Text("Question again".into())],
            vec![Block::Text("New answer".into())],
        ]
    );
    assert_eq!(
        s.summary.message_count,
        Some(3),
        "abandoned messages are not counted"
    );
}

#[test]
fn sessions_without_branches_are_all_active() {
    for id in [ID1, ID2, ID3, ID4] {
        let s = load(id).value;
        assert!(
            s.messages.iter().all(|m| m.branch == Branch::Active),
            "{id}"
        );
        assert_eq!(s.summary.message_count, Some(s.messages.len()), "{id}");
    }
}

#[test]
fn unknown_and_unsafe_ids_are_not_found() {
    for id in ["nope", "", "../x", "a/b", "a\\b", "..", "x\0y"] {
        let err = source().load(&SessionId(id.into())).unwrap_err();
        assert!(matches!(err, Error::NotFound(_)), "{id:?} -> {err:?}");
    }
}

#[test]
fn broken_lines_are_skipped_with_warnings() {
    let dir = TempDir::new();
    let mut data = Vec::new();
    data.extend_from_slice(USER_ROW.as_bytes());
    data.extend_from_slice(b"\nthis is not json\n");
    data.extend_from_slice(&[0u8; 64]);
    data.extend_from_slice(b"\n");
    data.extend_from_slice(&[0u8; 8]);
    data.extend_from_slice(b"\n\n   \n");
    data.extend_from_slice(
        br#"{"type":"user","uuid":"u2","parentUuid":"u1","message":{"role":"user","content":"bad "#,
    );
    data.extend_from_slice(&[0xff]);
    data.extend_from_slice(br#" byte"}}"#);
    data.extend_from_slice(b"\n{\"type\":\"user\",\"uuid\":\"u3\",\"par");
    dir.session("p", "abc", &data);
    let c = ClaudeCodeSource::new(dir.path())
        .load(&SessionId("abc".into()))
        .unwrap();
    assert_eq!(c.value.messages.len(), 2);
    match &c.value.messages[1].blocks[0] {
        Block::Text(t) => assert!(t.contains('\u{fffd}'), "{t:?}"),
        other => panic!("{other:?}"),
    }
    let msgs: Vec<_> = c.warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(
        msgs.iter().filter(|m| m.contains("NUL")).count(),
        1,
        "{msgs:?}"
    );
    assert!(msgs.iter().any(|m| m.contains("2 NUL")), "{msgs:?}");
    assert_eq!(
        msgs.iter().filter(|m| m.contains("UTF-8")).count(),
        1,
        "{msgs:?}"
    );
    let by_code = |code| {
        c.warnings
            .iter()
            .filter(|w| w.code == code)
            .collect::<Vec<_>>()
    };
    let nul = by_code(WarningCode::NulLines);
    assert_eq!((nul.len(), nul[0].args.clone()), (1, vec!["2".to_string()]));
    let lossy = by_code(WarningCode::LossyUtf8);
    assert_eq!(
        (lossy.len(), lossy[0].args.clone()),
        (1, vec!["1".to_string()])
    );
    let json = by_code(WarningCode::InvalidJsonLine);
    assert_eq!(json.len(), 2, "non-JSON line and partial last line");
    assert!(
        json.iter()
            .all(|w| w.args.len() == 1 && !w.args[0].is_empty())
    );
    let located: Vec<_> = c
        .warnings
        .iter()
        .filter_map(|w| w.location.as_deref())
        .collect();
    assert!(located.iter().any(|l| l.ends_with(":2")), "{located:?}");
    assert!(
        located.iter().any(|l| l.ends_with(":8")),
        "partial last line: {located:?}"
    );
}

#[test]
fn warnings_per_file_are_capped() {
    let dir = TempDir::new();
    let mut data = String::from(USER_ROW);
    for _ in 0..25 {
        data.push_str("\nnot json");
    }
    dir.session("p", "many", data.as_bytes());
    let c = ClaudeCodeSource::new(dir.path())
        .load(&SessionId("many".into()))
        .unwrap();
    assert_eq!(c.warnings.len(), 21, "20 individual + 1 summary");
    let last = c.warnings.last().unwrap();
    assert!(last.message.contains("5 more"));
    assert_eq!(last.code, WarningCode::MoreBrokenLines);
    assert_eq!(last.args, ["5"]);
}

#[test]
fn empty_session_loads_but_is_not_listed() {
    let dir = TempDir::new();
    dir.session("p", "empty", b"");
    dir.session("p", "good", USER_ROW.as_bytes());
    let src = ClaudeCodeSource::new(dir.path());
    let loaded = src.load(&SessionId("empty".into())).unwrap();
    assert!(loaded.value.messages.is_empty());
    let ids: Vec<_> = src
        .list()
        .unwrap()
        .value
        .into_iter()
        .map(|s| s.id.0)
        .collect();
    assert_eq!(ids, ["good"]);
}

#[test]
fn missing_root_gives_empty_list_with_warning() {
    let src = ClaudeCodeSource::new(PathBuf::from("/definitely/not/here"));
    let listed = src.list().unwrap();
    assert!(listed.value.is_empty());
    assert_eq!(listed.warnings.len(), 1);
    assert_eq!(listed.warnings[0].code, WarningCode::DirectoryNotFound);
    assert_eq!(listed.warnings[0].args, ["/definitely/not/here"]);
    assert!(matches!(
        src.load(&SessionId("x".into())).unwrap_err(),
        Error::NotFound(_)
    ));
}

#[test]
fn duplicate_ids_use_the_newest_file_and_warn() {
    let dir = TempDir::new();
    let old = dir.session(
        "p1",
        "dup",
        br#"{"type":"user","uuid":"u","message":{"content":"old"}}"#,
    );
    let new = dir.session(
        "p2",
        "dup",
        br#"{"type":"user","uuid":"u","message":{"content":"new"}}"#,
    );
    set_mtime(&old, UNIX_EPOCH + Duration::from_secs(1_000));
    set_mtime(&new, UNIX_EPOCH + Duration::from_secs(2_000));
    let c = ClaudeCodeSource::new(dir.path())
        .load(&SessionId("dup".into()))
        .unwrap();
    assert_eq!(c.value.messages[0].blocks, [Block::Text("new".into())]);
    let dup: Vec<_> = c
        .warnings
        .iter()
        .filter(|w| w.code == WarningCode::DuplicateSessionId)
        .collect();
    assert_eq!(dup.len(), 1);
    assert_eq!(dup[0].args[0], "dup");
    assert!(dup[0].args[1].contains("p2"), "{:?}", dup[0].args);
}

#[test]
fn updated_at_falls_back_to_file_mtime() {
    let dir = TempDir::new();
    let p = dir.session(
        "p",
        "nots",
        br#"{"type":"user","uuid":"u","message":{"content":"hi"}}"#,
    );
    set_mtime(&p, UNIX_EPOCH + Duration::from_secs(1_000_000));
    let c = ClaudeCodeSource::new(dir.path())
        .load(&SessionId("nots".into()))
        .unwrap();
    assert_eq!(
        c.value.summary.updated_at,
        Some(Timestamp::from_unix_millis(1_000_000_000))
    );
    assert_eq!(c.value.summary.started_at, None);
}

#[test]
fn source_files_are_never_modified() {
    let dir = TempDir::new();
    let copy = dir.path().join("projects");
    copy_dir(&fixtures(), &copy);
    let before = snapshot(&copy);
    let src = ClaudeCodeSource::new(&copy);
    for s in src.list().unwrap().value {
        src.load(&s.id).unwrap();
    }
    assert_eq!(before, snapshot(&copy));
}

#[test]
fn from_dirs_prefers_config_dir_and_falls_back_with_warning() {
    let dir = TempDir::new();
    let cfg = dir.path().join("cfg");
    let home = dir.path().join("home");
    fs::create_dir_all(cfg.join("projects")).unwrap();
    fs::create_dir_all(home.join(".claude/projects")).unwrap();

    let ok = ClaudeCodeSource::from_dirs(Some(cfg.clone()), Some(home.clone())).unwrap();
    assert!(ok.warnings.is_empty());
    assert_eq!(ok.value.root(), cfg.join("projects"));

    let missing = dir.path().join("missing");
    let fb = ClaudeCodeSource::from_dirs(Some(missing), Some(home.clone())).unwrap();
    assert_eq!(fb.warnings.len(), 1);
    assert_eq!(fb.warnings[0].code, WarningCode::ConfigDirFallback);
    assert_eq!(fb.warnings[0].args.len(), 1);
    assert_eq!(fb.value.root(), home.join(".claude/projects"));

    let plain = ClaudeCodeSource::from_dirs(None, Some(home.clone())).unwrap();
    assert!(plain.warnings.is_empty());
    assert_eq!(plain.value.root(), home.join(".claude/projects"));

    assert!(ClaudeCodeSource::from_dirs(None, None).is_err());
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            fs::copy(e.path(), &dest).unwrap();
            let m = fs::metadata(e.path()).unwrap().modified().unwrap();
            set_mtime(&dest, m);
        }
    }
}

fn snapshot(root: &std::path::Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let m = fs::metadata(&p).unwrap().modified().unwrap();
                out.insert(p.clone(), (fs::read(&p).unwrap(), m));
            }
        }
    }
    out
}

#[test]
fn sub_agent_files_do_not_appear_as_sessions() {
    // Layout confirmed on Claude Code 2.1.318: <session>/subagents/agent-<id>.jsonl
    let dir = TempDir::new();
    dir.session("p", "main", USER_ROW.as_bytes());
    let sub = dir.path().join("p/main/subagents");
    fs::create_dir_all(&sub).unwrap();
    fs::write(
        sub.join("agent-abc.jsonl"),
        br#"{"type":"user","uuid":"s1","isSidechain":true,"agentId":"abc","message":{"role":"user","content":"sub task"}}"#,
    )
    .unwrap();
    fs::write(
        sub.join("agent-abc.meta.json"),
        br#"{"agentType":"Explore","toolUseId":"t1"}"#,
    )
    .unwrap();
    let src = ClaudeCodeSource::new(dir.path());
    let ids: Vec<_> = src
        .list()
        .unwrap()
        .value
        .into_iter()
        .map(|s| s.id.0)
        .collect();
    assert_eq!(ids, ["main"]);
    assert!(matches!(
        src.load(&SessionId("agent-abc".into())).unwrap_err(),
        Error::NotFound(_)
    ));
}

#[test]
fn unreadable_messages_and_bad_timestamps_have_codes() {
    let dir = TempDir::new();
    let data = concat!(
        r#"{"type":"user","uuid":"u1","timestamp":"yesterday","message":{"content":"hi"}}"#,
        "\n",
        r#"{"type":"user","uuid":"u2","parentUuid":"u1","message":5}"#,
    );
    dir.session("p", "codes", data.as_bytes());
    let c = ClaudeCodeSource::new(dir.path())
        .load(&SessionId("codes".into()))
        .unwrap();
    let ts: Vec<_> = c
        .warnings
        .iter()
        .filter(|w| w.code == WarningCode::InvalidTimestamp)
        .collect();
    assert_eq!(ts.len(), 1, "{:?}", c.warnings);
    assert_eq!(ts[0].args, ["yesterday"]);
    let unreadable: Vec<_> = c
        .warnings
        .iter()
        .filter(|w| w.code == WarningCode::UnreadableMessage)
        .collect();
    assert_eq!(unreadable.len(), 1, "{:?}", c.warnings);
    assert_eq!(unreadable[0].args.len(), 1);
}
