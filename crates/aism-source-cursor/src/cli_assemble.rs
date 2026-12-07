//! Turns the message blobs of a CLI store into messages.

use std::collections::HashSet;

use aism_core::{Block, Message, Role, Warning, WarningCode};
use serde_json::Value;

use crate::text::user_query_segments;
use crate::warn::UnknownKinds;

const SOURCE: &str = "cursor-cli";

pub(crate) fn assemble(
    values: &[Value],
    default_model: Option<&str>,
    label: &str,
    warnings: &mut Vec<Warning>,
) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    let mut kinds = UnknownKinds::new(label);
    let mut block_kinds: HashSet<String> = HashSet::new();
    let mut previous_was_tool = false;
    for v in values {
        let role = v.get("role").and_then(Value::as_str);
        let is_tool = role == Some("tool");
        match role {
            Some("system") => continue,
            Some("user") => {
                if let Some(text) = user_text(v) {
                    out.push(Message::text(Role::User, text));
                }
            }
            Some("assistant") => {
                let blocks = assistant_blocks(v, label, &mut block_kinds, warnings);
                if !blocks.is_empty() {
                    let mut m = Message::new(Role::Assistant, blocks);
                    if let Some(model) = model_of(v).or(default_model) {
                        m = m.with_model(model);
                    }
                    out.push(m);
                }
            }
            Some("tool") => {
                let blocks = tool_results(v);
                if !blocks.is_empty() {
                    match out.last_mut() {
                        Some(last) if previous_was_tool && last.role == Role::Tool => {
                            last.blocks.extend(blocks)
                        }
                        _ => out.push(Message::new(Role::Tool, blocks)),
                    }
                }
            }
            other => kinds.report(warnings, SOURCE, other.unwrap_or("<none>")),
        }
        previous_was_tool = is_tool;
    }
    out
}

/// The user's own words: the contents of `<user_query>` tags. A message
/// without one is context that Cursor added, not something the user wrote.
fn user_text(v: &Value) -> Option<String> {
    let mut pieces = Vec::new();
    match v.get("content") {
        Some(Value::String(s)) => pieces.extend(user_query_segments(s)),
        Some(Value::Array(blocks)) => {
            for b in blocks {
                if b.get("type").and_then(Value::as_str) == Some("text")
                    && let Some(t) = b.get("text").and_then(Value::as_str)
                {
                    pieces.extend(user_query_segments(t));
                }
            }
        }
        _ => {}
    }
    (!pieces.is_empty()).then(|| pieces.join("\n\n"))
}

fn assistant_blocks(
    v: &Value,
    label: &str,
    seen: &mut HashSet<String>,
    warnings: &mut Vec<Warning>,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    match v.get("content") {
        Some(Value::String(s)) if !s.is_empty() => blocks.push(Block::Text(s.clone())),
        Some(Value::Array(items)) => {
            for b in items {
                let kind = b.get("type").and_then(Value::as_str).unwrap_or("<none>");
                match kind {
                    "text" => {
                        if let Some(t) = b.get("text").and_then(Value::as_str)
                            && !t.is_empty()
                        {
                            blocks.push(Block::Text(t.to_string()));
                        }
                    }
                    "reasoning" => {
                        if let Some(t) = b.get("text").and_then(Value::as_str)
                            && !t.is_empty()
                        {
                            blocks.push(Block::Thinking(t.to_string()));
                        }
                    }
                    "redacted-reasoning" => {}
                    "tool-call" => blocks.push(Block::ToolUse {
                        id: str_of(b, "toolCallId"),
                        name: b
                            .get("toolName")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown")
                            .to_string(),
                        input: match b.get("args") {
                            Some(Value::String(s)) => s.clone(),
                            Some(other) => other.to_string(),
                            None => "{}".to_string(),
                        },
                    }),
                    other => {
                        if seen.insert(other.to_string()) {
                            warnings.push(
                                Warning::coded(
                                    WarningCode::UnknownBlockType,
                                    vec![other.to_string()],
                                    format!("skipped a content block of unknown type: {other}"),
                                )
                                .at(label.to_string()),
                            );
                        }
                    }
                }
            }
        }
        _ => {}
    }
    blocks
}

fn tool_results(v: &Value) -> Vec<Block> {
    let is_error = v
        .pointer("/providerOptions/cursor/highLevelToolCallResult/isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Some(items) = v.get("content").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool-result"))
        .map(|b| Block::ToolResult {
            tool_use_id: str_of(b, "toolCallId"),
            content: match b.get("result") {
                Some(Value::String(s)) => s.clone(),
                None | Some(Value::Null) => String::new(),
                Some(other) => other.to_string(),
            },
            is_error,
        })
        .collect()
}

fn model_of(v: &Value) -> Option<&str> {
    v.pointer("/providerOptions/cursor/modelName")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}
