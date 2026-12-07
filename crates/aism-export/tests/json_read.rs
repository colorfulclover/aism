use aism_core::{
    Block, Branch, Exporter, Message, Role, Session, SessionId, SessionSummary, Timestamp,
    WarningCode,
};
use aism_export::{ExportOptions, JsonExporter, read_json};

fn ts(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

fn sample() -> Session {
    let summary = SessionSummary::new(SessionId("s1".into()))
        .with_title("日本語のタイトル")
        .with_cwd("/work/app")
        .with_git_branch("main")
        .with_started_at(ts("2026-01-01T00:00:00.000Z"))
        .with_updated_at(ts("2026-01-01T00:00:05.000Z"))
        .with_message_count(4);
    Session::new(
        summary,
        vec![
            Message::text(Role::User, "Hello\n\"there\"")
                .with_timestamp(ts("2026-01-01T00:00:00.000Z")),
            Message::new(
                Role::Assistant,
                vec![
                    Block::Thinking("hm".into()),
                    Block::Text("ok".into()),
                    Block::ToolUse {
                        id: "t1".into(),
                        name: "Read".into(),
                        input: r#"{"n":[1,2],"path":"/a"}"#.into(),
                    },
                ],
            )
            .with_timestamp(ts("2026-01-01T00:00:01.000Z"))
            .with_model("m1"),
            Message::new(
                Role::Tool,
                vec![Block::ToolResult {
                    tool_use_id: "t1".into(),
                    content: "boom".into(),
                    is_error: true,
                }],
            ),
            Message::text(Role::System, "note"),
            Message::text(Role::User, "left behind")
                .with_timestamp(ts("2026-01-01T00:00:04.000Z"))
                .with_branch(Branch::Abandoned),
        ],
    )
}

fn export(s: &Session) -> String {
    let mut buf = Vec::new();
    JsonExporter::new(ExportOptions::default())
        .export(s, &mut buf)
        .unwrap();
    String::from_utf8(buf).unwrap()
}

#[test]
fn the_exporters_json_reads_back_to_the_same_session() {
    let original = sample();
    let read = read_json(export(&original).as_bytes()).unwrap();
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
    assert_eq!(read.value, original);
}

#[test]
fn a_missing_or_unsupported_version_is_refused() {
    for (json, expect) in [
        (
            r#"{"session":{"id":"x"},"messages":[]}"#,
            "missing schema_version",
        ),
        (
            r#"{"schema_version":2,"session":{"id":"x"}}"#,
            "unsupported schema_version 2",
        ),
        (
            r#"{"schema_version":"1","session":{"id":"x"}}"#,
            "missing schema_version",
        ),
        ("not json", "not valid JSON"),
        (r#"{"schema_version":1}"#, "unexpected JSON shape"),
        (
            r#"{"schema_version":1,"session":{}}"#,
            "unexpected JSON shape",
        ),
    ] {
        let err = read_json(json.as_bytes()).unwrap_err().to_string();
        assert!(err.contains(expect), "{json}: {err}");
    }
}

#[test]
fn bad_parts_become_warnings_and_the_rest_is_kept() {
    let json = r#"{
      "schema_version": 1,
      "session": {"id": "x", "started_at": "yesterday"},
      "messages": [
        {"role": "robot", "blocks": [{"type": "text", "text": "skipped"}]},
        {"role": "user", "timestamp": "nonsense",
         "blocks": [{"type": "text", "text": "kept"}, {"type": "hologram"}, {"type": "hologram"}, {"nope": 1}]}
      ]
    }"#;
    let read = read_json(json.as_bytes()).unwrap();
    assert_eq!(read.value.messages.len(), 1);
    assert_eq!(
        read.value.messages[0].blocks,
        vec![Block::Text("kept".into())]
    );
    assert_eq!(read.value.messages[0].timestamp, None);
    assert_eq!(read.value.summary.started_at, None);
    let codes: Vec<_> = read
        .warnings
        .iter()
        .map(|w| (w.code, w.args.clone()))
        .collect();
    assert!(codes.contains(&(WarningCode::InvalidTimestamp, vec!["nonsense".into()])));
    assert!(codes.contains(&(WarningCode::InvalidTimestamp, vec!["yesterday".into()])));
    assert_eq!(
        codes
            .iter()
            .filter(|(c, a)| *c == WarningCode::UnknownBlockType && a == &["hologram"])
            .count(),
        1,
        "an unknown block type is reported once"
    );
    assert!(
        codes
            .iter()
            .any(|(c, a)| *c == WarningCode::UnknownBlockType && a == &["(no type)"])
    );
    assert!(
        codes
            .iter()
            .any(|(c, _)| *c == WarningCode::UnreadableMessage)
    );
}

#[test]
fn the_message_count_is_computed_when_missing() {
    let json = r#"{"schema_version":1,"session":{"id":"x"},"messages":[
        {"role":"user","blocks":[{"type":"text","text":"a"}]},
        {"role":"user","branch":"abandoned","blocks":[{"type":"text","text":"b"}]},
        {"role":"assistant","branch":"active","blocks":[{"type":"text","text":"c"}]}]}"#;
    let read = read_json(json.as_bytes()).unwrap().value;
    assert_eq!(read.summary.message_count, Some(2));
    assert_eq!(read.messages[1].branch, Branch::Abandoned);
    assert_eq!(read.messages[2].branch, Branch::Active);
    let given = r#"{"schema_version":1,"session":{"id":"x","message_count":9},"messages":[]}"#;
    assert_eq!(
        read_json(given.as_bytes())
            .unwrap()
            .value
            .summary
            .message_count,
        Some(9)
    );
}

#[test]
fn tool_input_that_is_not_json_text_comes_back_as_a_json_string() {
    let mut s = sample();
    s.messages[1].blocks = vec![Block::ToolUse {
        id: "a".into(),
        name: "n".into(),
        input: "not json".into(),
    }];
    let read = read_json(export(&s).as_bytes()).unwrap().value;
    assert_eq!(
        read.messages[1].blocks,
        vec![Block::ToolUse {
            id: "a".into(),
            name: "n".into(),
            input: "\"not json\"".into()
        }]
    );
}

#[test]
fn missing_block_fields_default_to_empty() {
    let json = r#"{"schema_version":1,"session":{"id":"x"},"messages":[
        {"role":"assistant","blocks":[{"type":"tool_use"},{"type":"tool_result"}]}]}"#;
    let read = read_json(json.as_bytes()).unwrap().value;
    assert_eq!(
        read.messages[0].blocks,
        vec![
            Block::ToolUse {
                id: String::new(),
                name: String::new(),
                input: "null".into()
            },
            Block::ToolResult {
                tool_use_id: String::new(),
                content: String::new(),
                is_error: false
            },
        ]
    );
}
