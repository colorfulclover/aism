use std::fs;
use std::path::Path;

use aism_core::{
    Block, Branch, Exporter, Message, Role, Session, SessionId, SessionSummary, Timestamp,
};
use aism_export::{
    BranchSelection, ExportOptions, JsonExporter, Language, MarkdownExporter, ToolDetail,
};
use serde_json::Value;

fn golden(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn render(exporter: &dyn Exporter, session: &Session) -> String {
    let mut buf = Vec::new();
    exporter.export(session, &mut buf).unwrap();
    String::from_utf8(buf).unwrap()
}

fn ts(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

fn basic() -> Session {
    let summary = SessionSummary::new(SessionId("s1".into()))
        .with_title("Demo")
        .with_cwd("/work/app")
        .with_git_branch("main")
        .with_started_at(ts("2026-01-01T00:00:00.000Z"))
        .with_updated_at(ts("2026-01-01T00:00:01.000Z"))
        .with_message_count(2);
    Session::new(
        summary,
        vec![
            Message::text(Role::User, "Hello").with_timestamp(ts("2026-01-01T00:00:00.000Z")),
            Message::text(Role::Assistant, "Hi there")
                .with_timestamp(ts("2026-01-01T00:00:01.000Z"))
                .with_model("model-x"),
        ],
    )
}

fn tools() -> Session {
    Session::new(
        SessionSummary::new(SessionId("t1".into())),
        vec![
            Message::text(Role::User, "Read a.txt"),
            Message::new(
                Role::Assistant,
                vec![
                    Block::Thinking("plan".into()),
                    Block::ToolUse {
                        id: "t1".into(),
                        name: "Read".into(),
                        input: r#"{"file":"a.txt"}"#.into(),
                    },
                ],
            ),
            Message::new(
                Role::Tool,
                vec![Block::ToolResult {
                    tool_use_id: "t1".into(),
                    content: "file text".into(),
                    is_error: false,
                }],
            ),
            Message::text(Role::Assistant, "Done"),
            Message::new(
                Role::Tool,
                vec![Block::ToolResult {
                    tool_use_id: "t2".into(),
                    content: "bad ```code``` here".into(),
                    is_error: true,
                }],
            ),
        ],
    )
}

fn abandoned() -> Session {
    Session::new(
        SessionSummary::new(SessionId("u1".into())).with_message_count(3),
        vec![
            Message::text(Role::User, "Q"),
            Message::text(Role::Assistant, "old").with_branch(Branch::Abandoned),
            Message::text(Role::User, "Q2"),
            Message::text(Role::Assistant, "new"),
        ],
    )
}

fn md(options: ExportOptions) -> MarkdownExporter {
    MarkdownExporter::new(options)
}

fn json(options: ExportOptions) -> JsonExporter {
    JsonExporter::new(options)
}

fn parsed(exporter: &dyn Exporter, session: &Session) -> Value {
    serde_json::from_str(&render(exporter, session)).unwrap()
}

// ---- Markdown -----------------------------------------------------------

#[test]
fn markdown_basic_in_english_and_japanese() {
    let en = render(&md(ExportOptions::default()), &basic());
    assert_eq!(en, golden("basic.en.md"));
    let ja = render(
        &md(ExportOptions::default().with_language(Language::Ja)),
        &basic(),
    );
    assert_eq!(ja, golden("basic.ja.md"));
}

#[test]
fn markdown_tools_default_hides_thinking_and_pretty_prints_input() {
    assert_eq!(
        render(&md(ExportOptions::default()), &tools()),
        golden("tools.default.md")
    );
}

#[test]
fn markdown_can_include_thinking() {
    let o = ExportOptions::default().with_include_thinking(true);
    assert_eq!(render(&md(o), &tools()), golden("tools.thinking.md"));
}

#[test]
fn markdown_can_omit_tool_content() {
    let o = ExportOptions::default().with_tool_detail(ToolDetail::Omit);
    assert_eq!(render(&md(o), &tools()), golden("tools.omit.md"));
}

#[test]
fn markdown_summary_cuts_long_tool_output_on_a_character_boundary() {
    let long = "あ".repeat(600);
    let session = Session::new(
        SessionSummary::new(SessionId("l1".into())),
        vec![Message::new(
            Role::Tool,
            vec![Block::ToolResult {
                tool_use_id: "t".into(),
                content: long.clone(),
                is_error: false,
            }],
        )],
    );
    let en = render(&md(ExportOptions::default()), &session);
    let expected_en = format!(
        "# l1\n\n- Session: l1\n\n## Tool\n\n**Tool result**\n\n```\n{}\n```\n\n_… (100 more characters)_\n",
        "あ".repeat(500)
    );
    assert_eq!(en, expected_en);
    let ja = render(
        &md(ExportOptions::default().with_language(Language::Ja)),
        &session,
    );
    assert!(ja.ends_with("\n\n_… (残り 100 文字)_\n"), "{ja}");

    let full = render(
        &md(ExportOptions::default().with_tool_detail(ToolDetail::Full)),
        &session,
    );
    assert!(full.contains(&long) && !full.contains("more characters"));
}

#[test]
fn markdown_abandoned_branch_is_hidden_by_default_and_shown_on_request() {
    assert_eq!(
        render(&md(ExportOptions::default()), &abandoned()),
        golden("abandoned.active.md")
    );
    let all = ExportOptions::default().with_branches(BranchSelection::All);
    assert_eq!(
        render(&md(all.clone()), &abandoned()),
        golden("abandoned.all.en.md")
    );
    assert_eq!(
        render(&md(all.with_language(Language::Ja)), &abandoned()),
        golden("abandoned.all.ja.md")
    );
}

#[test]
fn markdown_skips_messages_that_end_up_empty() {
    let session = Session::new(
        SessionSummary::new(SessionId("e1".into())),
        vec![Message::new(
            Role::Assistant,
            vec![Block::Thinking("only thoughts".into())],
        )],
    );
    assert_eq!(
        render(&md(ExportOptions::default()), &session),
        "# e1\n\n- Session: e1\n"
    );
}

#[test]
fn markdown_empty_session_has_only_the_header() {
    let session = Session::new(SessionSummary::new(SessionId("e".into())), vec![]);
    assert_eq!(
        render(&md(ExportOptions::default()), &session),
        "# e\n\n- Session: e\n"
    );
}

// ---- JSON ---------------------------------------------------------------

#[test]
fn json_basic_matches_the_golden_file() {
    assert_eq!(
        render(&json(ExportOptions::default()), &basic()),
        golden("basic.json")
    );
}

#[test]
fn json_defaults_keep_everything() {
    let v = parsed(&json(ExportOptions::default()), &abandoned());
    let messages = v["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[1]["branch"], "abandoned");
    assert_eq!(messages[1]["index"], 1);

    let v = parsed(&json(ExportOptions::default()), &tools());
    let kinds: Vec<_> = v["messages"][1]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["type"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds, ["thinking", "tool_use"]);
}

#[test]
fn json_tool_input_is_embedded_as_a_value_and_results_are_complete() {
    let v = parsed(&json(ExportOptions::default()), &tools());
    let tool_use = &v["messages"][1]["blocks"][1];
    assert_eq!(tool_use["input"]["file"], "a.txt");
    let result = &v["messages"][4]["blocks"][0];
    assert_eq!(result["content"], "bad ```code``` here");
    assert_eq!(result["is_error"], true);
}

#[test]
fn json_keeps_unparsable_input_as_a_string() {
    let session = Session::new(
        SessionSummary::new(SessionId("j".into())),
        vec![Message::new(
            Role::Assistant,
            vec![Block::ToolUse {
                id: "t".into(),
                name: "X".into(),
                input: "not json".into(),
            }],
        )],
    );
    let v = parsed(&json(ExportOptions::default()), &session);
    assert_eq!(v["messages"][0]["blocks"][0]["input"], "not json");
}

#[test]
fn json_options_can_narrow_the_output() {
    let o = ExportOptions::default()
        .with_branches(BranchSelection::Active)
        .with_include_thinking(false);
    let v = parsed(&json(o.clone()), &abandoned());
    assert_eq!(v["messages"].as_array().unwrap().len(), 3);
    let v = parsed(&json(o), &tools());
    assert_eq!(v["messages"][1]["blocks"].as_array().unwrap().len(), 1);
}

#[test]
fn json_is_not_affected_by_language_or_tool_detail() {
    let plain = render(&json(ExportOptions::default()), &tools());
    let other = ExportOptions::default()
        .with_language(Language::Ja)
        .with_tool_detail(ToolDetail::Omit);
    assert_eq!(render(&json(other), &tools()), plain);
}

#[test]
fn json_empty_session_has_an_empty_message_list() {
    let session = Session::new(SessionSummary::new(SessionId("e".into())), vec![]);
    let v = parsed(&json(ExportOptions::default()), &session);
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["messages"], Value::Array(vec![]));
}

#[test]
fn format_names() {
    assert_eq!(md(ExportOptions::default()).format_name(), "markdown");
    assert_eq!(json(ExportOptions::default()).format_name(), "json");
}

// ---- Language -----------------------------------------------------------

#[test]
fn language_parse_accepts_tags_and_locale_names() {
    for (input, expected) in [
        ("ja", Some(Language::Ja)),
        ("ja-JP", Some(Language::Ja)),
        ("ja_JP.UTF-8", Some(Language::Ja)),
        ("JA", Some(Language::Ja)),
        ("en", Some(Language::En)),
        ("EN-us", Some(Language::En)),
        ("en_US.UTF-8@euro", Some(Language::En)),
        ("fr", None),
        ("jaa", None),
        ("", None),
        ("  ", None),
    ] {
        assert_eq!(Language::parse(input), expected, "{input:?}");
    }
}

#[test]
fn the_default_language_is_english() {
    assert_eq!(Language::default(), Language::En);
}
