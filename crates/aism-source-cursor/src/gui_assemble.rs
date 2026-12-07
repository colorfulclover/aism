//! Turns the bubbles of a GUI composer into messages.

use aism_core::{Block, Message, Role, Timestamp, Warning, WarningCode};
use serde_json::Value;

use crate::warn::{Capped, UnknownKinds};

const SOURCE: &str = "cursor-gui";

/// A bubble as the store returned it.
pub(crate) enum Fetched {
    Missing,
    Broken,
    Found(Value),
}

pub(crate) fn assemble(
    items: Vec<(String, Fetched)>,
    label: &str,
    warnings: &mut Vec<Warning>,
) -> Vec<Message> {
    let mut out = Vec::new();
    let mut kinds = UnknownKinds::new(label);
    let mut capped = Capped::new(label);
    for (bubble_id, fetched) in items {
        let v = match fetched {
            Fetched::Found(v) => v,
            Fetched::Missing | Fetched::Broken => {
                capped.push(
                    warnings,
                    Warning::coded(
                        WarningCode::UnreadableMessage,
                        vec![bubble_id.clone()],
                        format!("could not read bubble {bubble_id}"),
                    )
                    .at(label.to_string()),
                );
                continue;
            }
        };
        let at = timestamp(&v, label, &mut capped, warnings);
        match v.get("type").and_then(Value::as_i64) {
            Some(1) => {
                if let Some(t) = non_empty(&v, "text").filter(|t| !t.trim().is_empty()) {
                    out.push(stamped(Message::text(Role::User, t), at));
                }
            }
            Some(2) => assistant(&v, &bubble_id, at, &mut out),
            other => kinds.report(
                warnings,
                SOURCE,
                &other.map_or("<none>".to_string(), |n| n.to_string()),
            ),
        }
    }
    capped.finish(warnings);
    out
}

fn assistant(v: &Value, bubble_id: &str, at: Option<Timestamp>, out: &mut Vec<Message>) {
    let mut blocks = Vec::new();
    if let Some(t) = non_empty(v, "thinking") {
        blocks.push(Block::Thinking(t));
    }
    if let Some(t) = non_empty(v, "text") {
        blocks.push(Block::Text(t));
    }
    let mut result = None;
    if let Some(td) = v.get("toolFormerData").filter(|t| t.is_object()) {
        let id = non_empty(td, "toolCallId").unwrap_or_else(|| bubble_id.to_string());
        blocks.push(Block::ToolUse {
            id: id.clone(),
            name: non_empty(td, "name").unwrap_or_else(|| "unknown".into()),
            input: non_empty(td, "rawArgs")
                .or_else(|| text_or_json(td.get("params")))
                .unwrap_or_else(|| "{}".into()),
        });
        let res = text_or_json(td.get("result"));
        let err = non_empty(td, "error");
        let failed = err.is_some() || td.get("status").and_then(Value::as_str) == Some("error");
        if let Some(content) = res.or(err.clone()) {
            result = Some(Block::ToolResult {
                tool_use_id: id,
                content,
                is_error: failed,
            });
        }
    }
    if !blocks.is_empty() {
        out.push(stamped(Message::new(Role::Assistant, blocks), at));
    }
    if let Some(r) = result {
        out.push(stamped(Message::new(Role::Tool, vec![r]), at));
    }
}

fn stamped(m: Message, at: Option<Timestamp>) -> Message {
    match at {
        Some(t) => m.with_timestamp(t),
        None => m,
    }
}

fn non_empty(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn text_or_json(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::String(_) | Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn timestamp(
    v: &Value,
    label: &str,
    capped: &mut Capped,
    warnings: &mut Vec<Warning>,
) -> Option<Timestamp> {
    let s = v.get("createdAt").and_then(Value::as_str)?;
    match Timestamp::parse(s) {
        Ok(t) => Some(t),
        Err(_) => {
            capped.push(
                warnings,
                Warning::coded(
                    WarningCode::InvalidTimestamp,
                    vec![s.to_string()],
                    format!("ignored an unreadable timestamp: {s}"),
                )
                .at(label.to_string()),
            );
            None
        }
    }
}
