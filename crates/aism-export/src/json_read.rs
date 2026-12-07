//! Reads the JSON that [`crate::JsonExporter`] writes (`schema_version` 1) back into a session.

use std::collections::BTreeSet;
use std::io::Read;

use aism_core::{
    Block, Branch, Collected, Error, Message, Result, Role, Session, SessionId, SessionSummary,
    Timestamp, Warning, WarningCode,
};
use serde::Deserialize;
use serde_json::Value;

const SUPPORTED_VERSION: u64 = 1;

#[derive(Deserialize)]
struct Document {
    session: SessionDoc,
    #[serde(default)]
    messages: Vec<MessageDoc>,
}

#[derive(Deserialize)]
struct SessionDoc {
    id: String,
    title: Option<String>,
    cwd: Option<String>,
    git_branch: Option<String>,
    started_at: Option<String>,
    updated_at: Option<String>,
    message_count: Option<usize>,
}

#[derive(Deserialize)]
struct MessageDoc {
    role: String,
    timestamp: Option<String>,
    model: Option<String>,
    branch: Option<String>,
    #[serde(default)]
    blocks: Vec<Value>,
}

/// Reads a session from aism's JSON.
///
/// Fails when the input is not JSON, has no `schema_version`, or has one other
/// than 1. Problems with single messages or blocks become warnings.
pub fn read_json(mut input: impl Read) -> Result<Collected<Session>> {
    let mut text = String::new();
    input.read_to_string(&mut text)?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| Error::Parse(format!("not valid JSON: {e}")))?;
    match value.get("schema_version").and_then(Value::as_u64) {
        Some(SUPPORTED_VERSION) => {}
        Some(other) => {
            return Err(Error::Parse(format!(
                "unsupported schema_version {other} (this version of aism reads {SUPPORTED_VERSION})"
            )));
        }
        None => return Err(Error::Parse("missing schema_version".into())),
    }
    let doc: Document = serde_json::from_value(value)
        .map_err(|e| Error::Parse(format!("unexpected JSON shape: {e}")))?;

    let mut warnings = Vec::new();
    let mut unknown_blocks = BTreeSet::new();
    let mut messages = Vec::new();
    for (i, m) in doc.messages.into_iter().enumerate() {
        let at = format!("message {}", i + 1);
        let Some(role) = role_of(&m.role) else {
            warnings.push(
                Warning::coded(
                    WarningCode::UnreadableMessage,
                    vec![format!("unknown role {:?}", m.role)],
                    format!("skipped a message with an unknown role {:?}", m.role),
                )
                .at(at),
            );
            continue;
        };
        let blocks: Vec<Block> = m
            .blocks
            .iter()
            .filter_map(|b| block_of(b, &at, &mut warnings, &mut unknown_blocks))
            .collect();
        let mut message = Message::new(role, blocks);
        if let Some(t) = parse_time(m.timestamp.as_deref(), &at, &mut warnings) {
            message = message.with_timestamp(t);
        }
        if let Some(model) = m.model {
            message = message.with_model(model);
        }
        if m.branch.as_deref() == Some("abandoned") {
            message = message.with_branch(Branch::Abandoned);
        }
        messages.push(message);
    }

    let s = doc.session;
    let mut summary = SessionSummary::new(SessionId(s.id));
    if let Some(v) = s.title {
        summary = summary.with_title(v);
    }
    if let Some(v) = s.cwd {
        summary = summary.with_cwd(v);
    }
    if let Some(v) = s.git_branch {
        summary = summary.with_git_branch(v);
    }
    if let Some(t) = parse_time(s.started_at.as_deref(), "session", &mut warnings) {
        summary = summary.with_started_at(t);
    }
    if let Some(t) = parse_time(s.updated_at.as_deref(), "session", &mut warnings) {
        summary = summary.with_updated_at(t);
    }
    let active = messages
        .iter()
        .filter(|m| m.branch == Branch::Active)
        .count();
    summary = summary.with_message_count(s.message_count.unwrap_or(active));
    Ok(Collected::new(Session::new(summary, messages)).with_warnings(warnings))
}

fn role_of(name: &str) -> Option<Role> {
    match name {
        "user" => Some(Role::User),
        "assistant" => Some(Role::Assistant),
        "tool" => Some(Role::Tool),
        "system" => Some(Role::System),
        _ => None,
    }
}

fn parse_time(value: Option<&str>, at: &str, warnings: &mut Vec<Warning>) -> Option<Timestamp> {
    let s = value?;
    match Timestamp::parse(s) {
        Ok(t) => Some(t),
        Err(_) => {
            warnings.push(
                Warning::coded(
                    WarningCode::InvalidTimestamp,
                    vec![s.to_string()],
                    format!("ignored an invalid timestamp {s:?}"),
                )
                .at(at),
            );
            None
        }
    }
}

fn str_field(b: &Value, key: &str) -> String {
    b.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn block_of(
    b: &Value,
    at: &str,
    warnings: &mut Vec<Warning>,
    unknown: &mut BTreeSet<String>,
) -> Option<Block> {
    match b.get("type").and_then(Value::as_str) {
        Some("text") => Some(Block::Text(str_field(b, "text"))),
        Some("thinking") => Some(Block::Thinking(str_field(b, "text"))),
        Some("tool_use") => Some(Block::ToolUse {
            id: str_field(b, "id"),
            name: str_field(b, "name"),
            input: b
                .get("input")
                .map_or_else(|| "null".to_string(), Value::to_string),
        }),
        Some("tool_result") => Some(Block::ToolResult {
            tool_use_id: str_field(b, "tool_use_id"),
            content: str_field(b, "content"),
            is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
        }),
        other => {
            let name = other.unwrap_or("(no type)").to_string();
            if unknown.insert(name.clone()) {
                warnings.push(
                    Warning::coded(
                        WarningCode::UnknownBlockType,
                        vec![name.clone()],
                        format!("skipped an unknown content block type {name:?}"),
                    )
                    .at(at),
                );
            }
            None
        }
    }
}
