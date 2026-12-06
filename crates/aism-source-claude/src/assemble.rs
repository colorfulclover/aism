//! Turns conversation rows into `aism-core` messages.

use std::collections::{BTreeSet, HashSet};

use aism_core::{Block, Branch, Message, Role, Timestamp, Warning, WarningCode};
use serde::Deserialize;
use serde_json::Value;

use crate::raw::{RawBlock, RawContent, RawMessage};
use crate::reader::Row;

pub(crate) struct Assembled {
    pub messages: Vec<Message>,
    pub ai_title: Option<String>,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
}

struct Pending {
    role: Role,
    blocks: Vec<Block>,
    timestamp: Option<Timestamp>,
    model: Option<String>,
    branch: Branch,
}

/// `off_branch` holds the lines of rows left behind by a rewind. They are kept and marked.
pub(crate) fn assemble(
    rows: &[Row],
    off_branch: &HashSet<usize>,
    label: &str,
    warnings: &mut Vec<Warning>,
) -> Assembled {
    let mut pending: Vec<Pending> = Vec::new();
    let mut ai_title = None;
    let (mut cwd, mut git_branch) = (None, None);
    let mut unknown_seen = BTreeSet::new();
    let mut last_key: Option<String> = None;

    for row in rows {
        let r = &row.raw;
        let at = format!("{label}:{}", row.line);
        let branch = if off_branch.contains(&row.line) {
            Branch::Abandoned
        } else {
            Branch::Active
        };
        if r.kind.as_deref() == Some("ai-title") {
            if let Some(t) = r.ai_title.as_ref().filter(|t| !t.trim().is_empty()) {
                ai_title = Some(t.clone());
            }
            continue;
        }
        if !r.is_conversation() {
            continue;
        }
        let Some(raw_message) = r.message.as_ref() else {
            continue;
        };
        let msg = match RawMessage::deserialize(raw_message) {
            Ok(m) => m,
            Err(e) => {
                warnings.push(
                    Warning::coded(
                        WarningCode::UnreadableMessage,
                        vec![e.to_string()],
                        format!("skipped an unreadable message: {e}"),
                    )
                    .at(at),
                );
                continue;
            }
        };

        let blocks = convert_content(msg.content, &at, warnings, &mut unknown_seen);
        let role = if !r.is_assistant() {
            if !blocks.is_empty() && blocks.iter().all(|b| matches!(b, Block::ToolResult { .. })) {
                Role::Tool
            } else {
                Role::User
            }
        } else {
            Role::Assistant
        };
        let timestamp = r
            .timestamp
            .as_deref()
            .and_then(|s| match Timestamp::parse(s) {
                Ok(t) => Some(t),
                Err(_) => {
                    warnings.push(
                        Warning::coded(
                            WarningCode::InvalidTimestamp,
                            vec![s.to_string()],
                            format!("ignored an invalid timestamp {s:?}"),
                        )
                        .at(&at),
                    );
                    None
                }
            });
        if let Some(c) = r.cwd.as_ref().filter(|c| !c.is_empty()) {
            cwd = Some(c.clone());
        }
        if let Some(b) = r.git_branch.as_ref().filter(|b| !b.is_empty()) {
            git_branch = Some(b.clone());
        }

        // Rows of one assistant response share a message id (or request id).
        let key = if r.is_assistant() {
            msg.id.clone().or_else(|| r.request_id.clone())
        } else {
            None
        };
        match pending.last_mut() {
            Some(prev)
                if key.is_some()
                    && key == last_key
                    && prev.role == Role::Assistant
                    && prev.branch == branch =>
            {
                prev.blocks.extend(blocks);
                prev.timestamp = prev.timestamp.or(timestamp);
                prev.model = prev.model.take().or(msg.model);
            }
            _ => pending.push(Pending {
                role,
                blocks,
                timestamp,
                model: msg.model,
                branch,
            }),
        }
        last_key = key;
    }

    let messages = pending
        .into_iter()
        .filter(|p| !p.blocks.is_empty())
        .map(|p| {
            let mut m = Message::new(p.role, p.blocks).with_branch(p.branch);
            if let Some(t) = p.timestamp {
                m = m.with_timestamp(t);
            }
            if let Some(model) = p.model {
                m = m.with_model(model);
            }
            m
        })
        .collect();
    Assembled {
        messages,
        ai_title,
        cwd,
        git_branch,
    }
}

fn convert_content(
    content: Option<RawContent>,
    at: &str,
    warnings: &mut Vec<Warning>,
    unknown_seen: &mut BTreeSet<String>,
) -> Vec<Block> {
    match content {
        None => Vec::new(),
        Some(RawContent::Text(s)) if s.is_empty() => Vec::new(),
        Some(RawContent::Text(s)) => vec![Block::Text(s)],
        Some(RawContent::Blocks(blocks)) => blocks
            .into_iter()
            .filter_map(|b| convert_block(b, at, warnings, unknown_seen))
            .collect(),
    }
}

fn convert_block(
    b: RawBlock,
    at: &str,
    warnings: &mut Vec<Warning>,
    unknown_seen: &mut BTreeSet<String>,
) -> Option<Block> {
    match b.kind.as_deref() {
        Some("text") => b.text.filter(|t| !t.is_empty()).map(Block::Text),
        Some("thinking") => b
            .thinking
            .filter(|t| !t.trim().is_empty())
            .map(Block::Thinking),
        Some("tool_use") => Some(Block::ToolUse {
            id: b.id.unwrap_or_default(),
            name: b.name.unwrap_or_default(),
            input: b
                .input
                .map_or_else(|| "null".to_string(), |v| v.to_string()),
        }),
        Some("tool_result") => Some(Block::ToolResult {
            tool_use_id: b.tool_use_id.unwrap_or_default(),
            content: flatten_result(b.content),
            is_error: b.is_error.unwrap_or(false),
        }),
        other => {
            let name = other.unwrap_or("(no type)");
            if unknown_seen.insert(name.to_string()) {
                warnings.push(
                    Warning::coded(
                        WarningCode::UnknownBlockType,
                        vec![name.to_string()],
                        format!("skipped an unknown content block type {name:?}"),
                    )
                    .at(at),
                );
            }
            None
        }
    }
}

/// A tool result is a string or a list of parts. Text parts are joined with line
/// breaks; other parts become a marker such as `[image]` (this loses information).
pub(crate) fn flatten_result(content: Option<Value>) -> String {
    match content {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s,
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::String(s) => s.clone(),
                Value::Object(o) => match o.get("type").and_then(Value::as_str) {
                    Some("text") => o
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    Some(kind) => format!("[{kind}]"),
                    None => "[unknown]".to_string(),
                },
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn flattens_strings_and_parts() {
        assert_eq!(flatten_result(None), "");
        assert_eq!(flatten_result(Some(json!("plain"))), "plain");
        assert_eq!(
            flatten_result(Some(
                json!([{"type":"text","text":"a"},{"type":"image"},"b",{"x":1}])
            )),
            "a\n[image]\nb\n[unknown]"
        );
    }
}
