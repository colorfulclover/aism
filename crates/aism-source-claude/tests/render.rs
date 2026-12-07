mod common;

use std::fs;

use aism_core::{
    Block, Branch, Collected, Message, RenderOptions, Rendered, Role, Session, SessionId,
    SessionSink, SessionSource, SessionSummary, Timestamp, WarningCode,
};
use aism_source_claude::{ClaudeCodeSource, ClaudeSink};
use common::TempDir;
use serde_json::Value;

fn t(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

fn tool_use(id: &str, input: &str) -> Block {
    Block::ToolUse {
        id: id.into(),
        name: "Read".into(),
        input: input.into(),
    }
}

fn tool_result(id: &str, content: &str, is_error: bool) -> Block {
    Block::ToolResult {
        tool_use_id: id.into(),
        content: content.into(),
        is_error,
    }
}

fn summary() -> SessionSummary {
    SessionSummary::new(SessionId("orig-1".into()))
        .with_title("Fix the \"build\"")
        .with_cwd("/work/my project")
        .with_git_branch("main")
}

fn msg(role: Role, blocks: Vec<Block>, at: &str) -> Message {
    Message::new(role, blocks).with_timestamp(t(at))
}

fn conversation() -> Session {
    Session::new(
        summary(),
        vec![
            msg(
                Role::User,
                vec![Block::Text("直して\n\"quoted\" and \\ backslash".into())],
                "2026-12-01T00:00:00.000Z",
            ),
            msg(
                Role::Assistant,
                vec![
                    Block::Text("Reading it.".into()),
                    tool_use("t1", r#"{"file_path":"/a b.rs","n":2}"#),
                ],
                "2026-12-01T00:00:01.000Z",
            )
            .with_model("model-x"),
            msg(
                Role::Tool,
                vec![tool_result("t1", "line1\nline2", false)],
                "2026-12-01T00:00:02.000Z",
            ),
            msg(
                Role::Assistant,
                vec![Block::Text("Done.".into())],
                "2026-12-01T00:00:03.000Z",
            )
            .with_model("model-x"),
            msg(
                Role::Assistant,
                vec![Block::Text("Second answer.".into())],
                "2026-12-01T00:00:04.000Z",
            )
            .with_model("model-x"),
            msg(
                Role::User,
                vec![Block::Text("old try".into())],
                "2026-12-01T00:00:05.000Z",
            )
            .with_branch(Branch::Abandoned),
        ],
    )
}

fn render(s: &Session, o: &RenderOptions) -> Collected<Rendered> {
    ClaudeSink.render(s, o).unwrap()
}

fn lines(r: &Rendered) -> Vec<Value> {
    String::from_utf8(r.files[0].bytes.clone())
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn rows(r: &Rendered) -> Vec<Value> {
    lines(r)
        .into_iter()
        .filter(|l| l["type"] == "user" || l["type"] == "assistant")
        .collect()
}

/// Writes the rendered files under a temporary `projects` directory and reads them back.
fn read_back(r: &Rendered) -> Collected<Session> {
    let dir = TempDir::new();
    for f in &r.files {
        let path = dir.path().join(&f.relative_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &f.bytes).unwrap();
    }
    ClaudeCodeSource::new(dir.path())
        .load(&r.session_id)
        .unwrap()
}

#[test]
fn a_session_survives_a_write_and_read_back() {
    let original = conversation();
    let out = render(&original, &RenderOptions::new());
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let back = read_back(&out.value).value;
    let expected: Vec<&Message> = original.active_messages().collect();
    assert_eq!(back.messages.len(), expected.len());
    for (got, want) in back.messages.iter().zip(&expected) {
        assert_eq!(got.role, want.role);
        assert_eq!(got.blocks, want.blocks);
        assert_eq!(got.timestamp, want.timestamp);
        assert_eq!(got.model, want.model);
        assert_eq!(got.branch, Branch::Active);
    }
    let s = &back.summary;
    assert_eq!(s.id, out.value.session_id);
    assert_eq!(s.title.as_deref(), Some("Fix the \"build\""));
    assert_eq!(s.cwd.as_deref(), Some("/work/my project"));
    assert_eq!(s.git_branch.as_deref(), Some("main"));
    assert_eq!(s.message_count, Some(5));
    assert_eq!(s.started_at, Some(t("2026-12-01T00:00:00.000Z")));
}

#[test]
fn the_file_goes_under_the_project_directory_named_after_the_cwd() {
    let out = render(&conversation(), &RenderOptions::new()).value;
    assert_eq!(out.files.len(), 1);
    let path = out.files[0]
        .relative_path
        .to_string_lossy()
        .replace('\\', "/");
    assert_eq!(path, format!("-work-my-project/{}.jsonl", out.session_id.0));
    let o = RenderOptions::new().with_cwd("/other/place");
    let out = render(&conversation(), &o).value;
    let path = out.files[0]
        .relative_path
        .to_string_lossy()
        .replace('\\', "/");
    assert!(path.starts_with("-other-place/"), "{path}");
    assert_eq!(rows(&out)[0]["cwd"], "/other/place");
}

#[test]
fn a_session_without_a_cwd_needs_one_from_the_caller() {
    let mut s = conversation();
    s.summary.cwd = None;
    assert!(ClaudeSink.render(&s, &RenderOptions::new()).is_err());
    let ok = ClaudeSink.render(&s, &RenderOptions::new().with_cwd("/w"));
    assert!(ok.is_ok());
    assert!(
        ClaudeSink
            .render(&s, &RenderOptions::new().with_cwd(""))
            .is_err()
    );
}

#[test]
fn rows_have_the_fields_every_real_row_has_and_form_one_chain() {
    let out = render(&conversation(), &RenderOptions::new()).value;
    let rows = rows(&out);
    assert_eq!(rows.len(), 6, "5 messages, one of them in two rows");
    let sid = &out.session_id.0;
    let mut previous: Option<String> = None;
    for row in &rows {
        for key in [
            "parentUuid",
            "isSidechain",
            "type",
            "message",
            "uuid",
            "timestamp",
            "userType",
            "entrypoint",
            "cwd",
            "sessionId",
            "version",
            "gitBranch",
        ] {
            assert!(row.get(key).is_some(), "{key} missing in {row}");
        }
        assert_eq!(row["sessionId"], sid.as_str());
        assert_eq!(row["isSidechain"], false);
        assert_eq!(row["userType"], "external");
        assert_eq!(row["entrypoint"], "cli");
        assert_eq!(row["version"], "2.1.318");
        assert_eq!(row["gitBranch"], "main");
        let uuid = row["uuid"].as_str().unwrap().to_string();
        assert_eq!(
            row["parentUuid"],
            previous.clone().map_or(Value::Null, Value::from)
        );
        assert_eq!(uuid.len(), 36);
        previous = Some(uuid);
    }
    let uuids: std::collections::HashSet<_> = rows.iter().map(|r| r["uuid"].clone()).collect();
    assert_eq!(uuids.len(), rows.len(), "uuids are unique");
    assert_eq!(sid.len(), 36);
}

#[test]
fn an_assistant_message_is_one_row_per_block_with_a_shared_message_id() {
    let out = render(&conversation(), &RenderOptions::new()).value;
    let rows = rows(&out);
    let a: Vec<&Value> = rows.iter().filter(|r| r["type"] == "assistant").collect();
    assert_eq!(a.len(), 4);
    // The first assistant message has two blocks; the next two are separate messages.
    assert_eq!(a[0]["message"]["id"], a[1]["message"]["id"]);
    assert_ne!(a[1]["message"]["id"], a[2]["message"]["id"]);
    assert_ne!(a[2]["message"]["id"], a[3]["message"]["id"]);
    assert_eq!(a[0]["message"]["content"][0]["type"], "text");
    assert_eq!(a[1]["message"]["content"][0]["type"], "tool_use");
    assert_eq!(a[0]["message"]["model"], "model-x");
    assert_eq!(a[0]["message"]["role"], "assistant");
    assert_eq!(a[0]["message"]["stop_reason"], Value::Null);
    assert_eq!(a[1]["message"]["stop_reason"], "tool_use");
    assert_eq!(a[2]["message"]["stop_reason"], "end_turn");
    assert!(a[0]["message"]["id"].as_str().unwrap().starts_with("msg_"));
}

#[test]
fn user_text_is_a_plain_string_and_tool_results_are_blocks() {
    let out = render(&conversation(), &RenderOptions::new()).value;
    let rows = rows(&out);
    assert_eq!(
        rows[0]["message"]["content"],
        "直して\n\"quoted\" and \\ backslash"
    );
    let tool = rows
        .iter()
        .find(|r| r["type"] == "user" && r["message"]["content"].is_array());
    let tool = tool.expect("the tool result row");
    assert_eq!(tool["message"]["role"], "user");
    let block = &tool["message"]["content"][0];
    assert_eq!(block["type"], "tool_result");
    assert_eq!(block["tool_use_id"], "t1");
    assert_eq!(block["content"], "line1\nline2");
    assert_eq!(block["is_error"], false);
}

#[test]
fn tool_input_stays_json_when_it_is_json() {
    let s = Session::new(
        summary(),
        vec![msg(
            Role::Assistant,
            vec![tool_use("a", r#"{"x":[1,2]}"#), tool_use("b", "not json")],
            "2026-12-01T00:00:00.000Z",
        )],
    );
    let rows = rows(&render(&s, &RenderOptions::new()).value);
    assert_eq!(rows[0]["message"]["content"][0]["input"]["x"][1], 2);
    assert_eq!(rows[1]["message"]["content"][0]["input"], "not json");
}

#[test]
fn tool_errors_are_kept() {
    let s = Session::new(
        summary(),
        vec![msg(
            Role::Tool,
            vec![tool_result("a", "boom", true)],
            "2026-12-01T00:00:00.000Z",
        )],
    );
    let out = render(&s, &RenderOptions::new()).value;
    assert_eq!(rows(&out)[0]["message"]["content"][0]["is_error"], true);
    let back = read_back(&out).value;
    assert_eq!(
        back.messages[0].blocks,
        vec![tool_result("a", "boom", true)]
    );
}

#[test]
fn thinking_is_not_written_and_a_warning_says_so() {
    let s = Session::new(
        summary(),
        vec![
            msg(
                Role::Assistant,
                vec![
                    Block::Thinking("hmm".into()),
                    Block::Thinking("hmm again".into()),
                    Block::Text("answer".into()),
                ],
                "2026-12-01T00:00:00.000Z",
            ),
            msg(
                Role::Assistant,
                vec![Block::Thinking("only thoughts".into())],
                "2026-12-01T00:00:01.000Z",
            ),
        ],
    );
    let out = render(&s, &RenderOptions::new());
    let text = String::from_utf8(out.value.files[0].bytes.clone()).unwrap();
    assert!(!text.contains("hmm") && !text.contains("only thoughts"));
    let kinds: Vec<_> = out
        .warnings
        .iter()
        .map(|w| (w.code, w.args.clone()))
        .collect();
    let thinking = kinds
        .iter()
        .filter(|(_, a)| a == &["thinking".to_string()])
        .count();
    assert_eq!(thinking, 2, "one warning per message that had thinking");
    assert!(kinds.contains(&(WarningCode::NotImported, vec!["empty-message".to_string()])));
    assert_eq!(
        rows(&out.value).len(),
        1,
        "the thinking-only message is dropped"
    );
}

#[test]
fn system_messages_are_not_written() {
    let s = Session::new(
        summary(),
        vec![
            msg(
                Role::System,
                vec![Block::Text("internal".into())],
                "2026-12-01T00:00:00.000Z",
            ),
            msg(
                Role::User,
                vec![Block::Text("hi".into())],
                "2026-12-01T00:00:01.000Z",
            ),
        ],
    );
    let out = render(&s, &RenderOptions::new());
    assert_eq!(rows(&out.value).len(), 1);
    assert!(
        out.warnings
            .iter()
            .any(|w| w.code == WarningCode::NotImported && w.args == ["system-message"])
    );
    assert!(
        !String::from_utf8(out.value.files[0].bytes.clone())
            .unwrap()
            .contains("internal")
    );
}

#[test]
fn a_missing_timestamp_borrows_the_previous_one_with_a_warning() {
    let s = Session::new(
        summary(),
        vec![
            msg(
                Role::User,
                vec![Block::Text("a".into())],
                "2026-12-01T00:00:00.000Z",
            ),
            Message::text(Role::Assistant, "b"),
        ],
    );
    let out = render(&s, &RenderOptions::new());
    assert_eq!(rows(&out.value)[1]["timestamp"], "2026-12-01T00:00:00.000Z");
    let w: Vec<_> = out
        .warnings
        .iter()
        .filter(|w| w.code == WarningCode::TimestampFilled)
        .collect();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].args, ["2"]);
}

#[test]
fn a_session_with_nothing_to_write_is_an_error() {
    let s = Session::new(summary(), vec![]);
    assert!(ClaudeSink.render(&s, &RenderOptions::new()).is_err());
    let only_abandoned = Session::new(
        summary(),
        vec![Message::text(Role::User, "x").with_branch(Branch::Abandoned)],
    );
    assert!(
        ClaudeSink
            .render(&only_abandoned, &RenderOptions::new())
            .is_err()
    );
}

#[test]
fn the_same_session_always_gets_the_same_ids_unless_asked_otherwise() {
    let s = conversation();
    let a = render(&s, &RenderOptions::new()).value;
    let b = render(&s, &RenderOptions::new()).value;
    assert_eq!(a, b, "rendering is deterministic");
    let c = render(&s, &RenderOptions::new().with_new_id(true)).value;
    let d = render(&s, &RenderOptions::new().with_new_id(true)).value;
    assert_ne!(a.session_id, c.session_id);
    assert_ne!(c.session_id, d.session_id);
    let other = Session::new(
        SessionSummary::new(SessionId("orig-2".into())).with_cwd("/work/my project"),
        s.messages.clone(),
    );
    assert_ne!(
        a.session_id,
        render(&other, &RenderOptions::new()).value.session_id
    );
}

#[test]
fn a_session_without_a_title_writes_no_title_row() {
    let mut s = conversation();
    s.summary.title = None;
    let out = render(&s, &RenderOptions::new()).value;
    assert!(lines(&out).iter().all(|l| l["type"] != "ai-title"));
    let titled = render(&conversation(), &RenderOptions::new()).value;
    assert_eq!(lines(&titled)[0]["type"], "ai-title");
    assert_eq!(lines(&titled)[0]["sessionId"], titled.session_id.0.as_str());
}

#[test]
fn the_file_is_json_lines_ending_with_a_newline() {
    let out = render(&conversation(), &RenderOptions::new()).value;
    let bytes = &out.files[0].bytes;
    assert_eq!(bytes.last(), Some(&b'\n'));
    assert!(!bytes.windows(2).any(|w| w == b"\n\n"));
}

#[test]
fn empty_text_and_an_empty_title_are_not_written() {
    let mut s = Session::new(
        summary(),
        vec![msg(
            Role::Assistant,
            vec![Block::Text(String::new()), Block::Text("x".into())],
            "2026-12-01T00:00:00.000Z",
        )],
    );
    s.summary.title = Some(String::new());
    let out = render(&s, &RenderOptions::new()).value;
    assert!(lines(&out).iter().all(|l| l["type"] != "ai-title"));
    let rows = rows(&out);
    assert_eq!(rows.len(), 1, "the empty block makes no row");
    assert_eq!(rows[0]["message"]["content"][0]["text"], "x");
}
