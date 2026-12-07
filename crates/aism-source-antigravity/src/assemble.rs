//! Turns transcript rows into messages (see `docs/design/aism-source-antigravity.md`).

use std::collections::{HashSet, VecDeque};

use aism_core::{Block, Message, Role, Timestamp, Warning, WarningCode};

use crate::reader::Row;

pub(crate) struct Assembled {
    pub messages: Vec<Message>,
    /// Whether the first row is a system message, which marks a subagent run.
    pub first_is_system: bool,
}

pub(crate) fn assemble(rows: &[Row], label: &str, warnings: &mut Vec<Warning>) -> Assembled {
    let first_is_system = rows.first().is_some_and(|r| {
        (r.raw.source.as_str(), r.raw.kind.as_str()) == ("SYSTEM", "SYSTEM_MESSAGE")
    });
    let mut messages: Vec<Message> = Vec::new();
    // Ids of the calls of the last assistant row that have no result yet.
    let mut pending: VecDeque<String> = VecDeque::new();
    // The tool message that consecutive results are added to.
    let mut group: Option<usize> = None;
    let mut unknown_seen: HashSet<(String, String)> = HashSet::new();

    for row in rows {
        let r = &row.raw;
        let at = format!("{label}:{}", row.line);
        match (r.source.as_str(), r.kind.as_str()) {
            ("USER_EXPLICIT", "USER_INPUT") => {
                group = None;
                pending.clear();
                if let Some(text) = non_empty(&r.content) {
                    let msg = Message::new(Role::User, vec![Block::Text(text.to_string())]);
                    messages.push(stamp(
                        msg,
                        timestamp(r.created_at.as_deref(), &at, warnings),
                    ));
                }
            }
            ("MODEL", "PLANNER_RESPONSE") => {
                group = None;
                pending.clear();
                let mut blocks = Vec::new();
                if let Some(t) = non_empty(&r.thinking) {
                    blocks.push(Block::Thinking(t.to_string()));
                }
                if let Some(t) = non_empty(&r.content) {
                    blocks.push(Block::Text(t.to_string()));
                }
                let step = r.step_index.unwrap_or(row.line as i64);
                for (n, call) in r.tool_calls.iter().flatten().enumerate() {
                    let id = format!("s{step}-{n}");
                    pending.push_back(id.clone());
                    blocks.push(Block::ToolUse {
                        id,
                        name: call.name.clone().unwrap_or_else(|| "unknown".into()),
                        input: call
                            .args
                            .as_ref()
                            .and_then(|a| serde_json::to_string(a).ok())
                            .unwrap_or_else(|| "{}".into()),
                    });
                }
                if blocks.is_empty() {
                    continue;
                }
                let mut msg = Message::new(Role::Assistant, blocks);
                if let Some(m) = &r.model {
                    msg = msg.with_model(m.clone());
                }
                messages.push(stamp(
                    msg,
                    timestamp(r.created_at.as_deref(), &at, warnings),
                ));
            }
            ("MODEL", "GENERIC") => {
                let is_error = r.status.as_deref() == Some("ERROR");
                let content = non_empty(&r.content)
                    .or_else(|| non_empty(&r.error))
                    .unwrap_or("")
                    .to_string();
                let block = Block::ToolResult {
                    tool_use_id: pending.pop_front().unwrap_or_default(),
                    content,
                    is_error,
                };
                match group {
                    Some(i) => messages[i].blocks.push(block),
                    None => {
                        let msg = Message::new(Role::Tool, vec![block]);
                        messages.push(stamp(
                            msg,
                            timestamp(r.created_at.as_deref(), &at, warnings),
                        ));
                        group = Some(messages.len() - 1);
                    }
                }
            }
            ("SYSTEM", "SYSTEM_MESSAGE") => group = None,
            (source, kind) => {
                group = None;
                if unknown_seen.insert((source.to_string(), kind.to_string())) {
                    warnings.push(
                        Warning::coded(
                            WarningCode::UnknownStepKind,
                            vec![source.to_string(), kind.to_string()],
                            format!("skipped a step of unknown kind {source}/{kind}"),
                        )
                        .at(at),
                    );
                }
            }
        }
    }
    Assembled {
        messages,
        first_is_system,
    }
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|t| !t.is_empty())
}

fn stamp(msg: Message, t: Option<Timestamp>) -> Message {
    match t {
        Some(t) => msg.with_timestamp(t),
        None => msg,
    }
}

fn timestamp(value: Option<&str>, at: &str, warnings: &mut Vec<Warning>) -> Option<Timestamp> {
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
