//! Renders a session as a Claude Code transcript (`<project>/<id>.jsonl`).
//!
//! No I/O happens here. Which fields Claude Code needs to list and resume a
//! session is only partly known (docs/design/aism-import.md): this writes the
//! fields every conversation row has in real transcripts and nothing else.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aism_core::{
    Block, Collected, RenderOptions, Rendered, RenderedFile, Result, Role, Session, SessionId,
    SessionSink, Timestamp, Warning, WarningCode,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The Claude Code version recorded on imported rows (the one the format was observed on).
const RECORDED_VERSION: &str = "2.1.318";

/// Writes sessions in Claude Code's storage format.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeSink;

impl SessionSink for ClaudeSink {
    fn name(&self) -> &str {
        "claude"
    }

    fn render(&self, session: &Session, options: &RenderOptions) -> Result<Collected<Rendered>> {
        let cwd = options
            .cwd
            .clone()
            .or_else(|| session.summary.cwd.clone())
            .filter(|c| !c.is_empty())
            .ok_or_else(|| {
                aism_core::Error::Parse(
                    "the session has no working directory; give one with --cwd".into(),
                )
            })?;
        let id = session_uuid(&session.summary.id, options.new_id);
        let mut warnings = Vec::new();
        let mut lines: Vec<Value> = Vec::new();
        let git_branch = session.summary.git_branch.clone().unwrap_or_default();
        let base = Base {
            session_id: &id,
            cwd: &cwd,
            git_branch: &git_branch,
        };

        if let Some(title) = session.summary.title.as_deref().filter(|t| !t.is_empty()) {
            lines.push(json!({"type": "ai-title", "aiTitle": title, "sessionId": id}));
        }

        let mut parent: Option<String> = None;
        let mut last_time: Option<Timestamp> = session.summary.started_at;
        for (n, message) in session.active_messages().enumerate() {
            let number = n + 1;
            let blocks = renderable_blocks(message.role, &message.blocks, &mut warnings);
            if blocks.is_empty() {
                warnings.push(not_imported("empty-message"));
                continue;
            }
            if message.role == Role::System {
                continue;
            }
            let time = match message.timestamp {
                Some(t) => t,
                None => {
                    warnings.push(Warning::coded(
                        WarningCode::TimestampFilled,
                        vec![number.to_string()],
                        format!("message {number} has no timestamp; a neighbouring one was used"),
                    ));
                    last_time.unwrap_or_else(|| Timestamp::from_unix_millis(0))
                }
            };
            last_time = Some(time);
            let stamp = time.to_rfc3339();
            if message.role == Role::Assistant {
                let model = message.model.as_deref().unwrap_or("<synthetic>");
                let message_id = format!("msg_{}", &hex_of(&derive(&id, "msg", n))[..24]);
                let last = blocks.len() - 1;
                for (i, block) in blocks.iter().enumerate() {
                    let uuid = line_uuid(&id, n, i);
                    let stop = if i == last {
                        stop_reason(block)
                    } else {
                        Value::Null
                    };
                    lines.push(base.row(
                        "assistant",
                        &uuid,
                        parent.as_deref(),
                        &stamp,
                        json!({
                            "id": message_id,
                            "type": "message",
                            "role": "assistant",
                            "model": model,
                            "content": [block],
                            "stop_reason": stop,
                            "stop_sequence": null,
                            "usage": {"input_tokens": 0, "output_tokens": 0},
                        }),
                    ));
                    parent = Some(uuid);
                }
            } else {
                let uuid = line_uuid(&id, n, 0);
                let content = match blocks.as_slice() {
                    [Value::Object(o)] if o.get("type") == Some(&json!("text")) => {
                        o.get("text").cloned().unwrap_or(Value::Null)
                    }
                    _ => Value::Array(blocks),
                };
                lines.push(base.row(
                    "user",
                    &uuid,
                    parent.as_deref(),
                    &stamp,
                    json!({"role": "user", "content": content}),
                ));
                parent = Some(uuid);
            }
        }
        if parent.is_none() {
            return Err(aism_core::Error::Parse(
                "the session has no messages to write".into(),
            ));
        }

        let mut bytes = Vec::new();
        for line in &lines {
            serde_json::to_writer(&mut bytes, line)
                .map_err(|e| aism_core::Error::Parse(e.to_string()))?;
            bytes.push(b'\n');
        }
        let path = format!("{}/{}.jsonl", project_dir_name(&cwd), id);
        let rendered = Rendered::new(SessionId(id), vec![RenderedFile::new(path, bytes)]);
        Ok(Collected::new(rendered).with_warnings(warnings))
    }
}

struct Base<'a> {
    session_id: &'a str,
    cwd: &'a str,
    git_branch: &'a str,
}

impl Base<'_> {
    fn row(
        &self,
        kind: &str,
        uuid: &str,
        parent: Option<&str>,
        timestamp: &str,
        message: Value,
    ) -> Value {
        json!({
            "parentUuid": parent,
            "isSidechain": false,
            "type": kind,
            "message": message,
            "uuid": uuid,
            "timestamp": timestamp,
            "userType": "external",
            "entrypoint": "cli",
            "cwd": self.cwd,
            "sessionId": self.session_id,
            "version": RECORDED_VERSION,
            "gitBranch": self.git_branch,
        })
    }
}

fn not_imported(what: &str) -> Warning {
    Warning::coded(
        WarningCode::NotImported,
        vec![what.to_string()],
        format!("did not write a {what}"),
    )
}

/// The blocks that are written. Thinking is left out: its signature cannot be
/// reproduced, and a thinking block without one may be refused when the
/// session is resumed. System messages are Claude Code's own records.
fn renderable_blocks(role: Role, blocks: &[Block], warnings: &mut Vec<Warning>) -> Vec<Value> {
    if role == Role::System {
        warnings.push(not_imported("system-message"));
        return Vec::new();
    }
    let mut thinking_seen = false;
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Text(t) if !t.is_empty() => out.push(json!({"type": "text", "text": t})),
            Block::Text(_) => {}
            Block::Thinking(_) => {
                if !thinking_seen {
                    thinking_seen = true;
                    warnings.push(not_imported("thinking"));
                }
            }
            Block::ToolUse { id, name, input } => out.push(json!({
                "type": "tool_use",
                "id": id,
                "name": name,
                "input": serde_json::from_str::<Value>(input).unwrap_or_else(|_| json!(input)),
            })),
            Block::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => out.push(json!({
                "type": "tool_result",
                "tool_use_id": tool_use_id,
                "content": content,
                "is_error": is_error,
            })),
            _ => {}
        }
    }
    out
}

fn stop_reason(block: &Value) -> Value {
    if block.get("type") == Some(&json!("tool_use")) {
        json!("tool_use")
    } else {
        json!("end_turn")
    }
}

/// The directory name Claude Code uses for a working directory: every
/// character that is not an ASCII letter or digit becomes `-`.
pub(crate) fn project_dir_name(cwd: &str) -> String {
    cwd.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// The id of the imported session: derived from the original id, so importing
/// the same session twice gives the same id. `fresh` mixes in the clock.
fn session_uuid(original: &SessionId, fresh: bool) -> String {
    let mut h = Sha256::new();
    h.update(b"aism/claude/session/");
    h.update(original.0.as_bytes());
    if fresh {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        h.update(nanos.to_le_bytes());
        h.update(std::process::id().to_le_bytes());
        h.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    }
    uuid_from(h.finalize().as_slice())
}

fn line_uuid(session: &str, message: usize, part: usize) -> String {
    let mut h = Sha256::new();
    h.update(b"aism/claude/line/");
    h.update(session.as_bytes());
    h.update(message.to_le_bytes());
    h.update(part.to_le_bytes());
    uuid_from(h.finalize().as_slice())
}

fn derive(session: &str, what: &str, n: usize) -> Vec<u8> {
    let mut h = Sha256::new();
    h.update(b"aism/claude/");
    h.update(what.as_bytes());
    h.update(session.as_bytes());
    h.update(n.to_le_bytes());
    h.finalize().to_vec()
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The first 16 bytes of a hash, with the version (5) and variant bits set.
fn uuid_from(hash: &[u8]) -> String {
    let mut b = [0u8; 16];
    b.copy_from_slice(&hash[..16]);
    b[6] = (b[6] & 0x0f) | 0x50;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex_of(&b);
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_names_replace_everything_but_ascii_alphanumerics() {
        assert_eq!(
            project_dir_name("/Users/kato.hiroki/Repositories/private/cc-aism-workspace"),
            "-Users-kato-hiroki-Repositories-private-cc-aism-workspace"
        );
        assert_eq!(project_dir_name("/a b/c_d"), "-a-b-c-d");
        assert_eq!(project_dir_name("C:\\work\\x"), "C--work-x");
        assert_eq!(project_dir_name("/日本語/x"), "-----x");
    }

    #[test]
    fn uuids_have_the_version_and_variant_bits_and_the_usual_shape() {
        let u = uuid_from(&[0xff; 32]);
        assert_eq!(u, "ffffffff-ffff-5fff-bfff-ffffffffffff");
        assert_eq!(u.len(), 36);
    }

    #[test]
    fn derived_ids_are_stable_and_distinct() {
        let a = SessionId("s".into());
        assert_eq!(session_uuid(&a, false), session_uuid(&a, false));
        assert_ne!(session_uuid(&a, false), session_uuid(&a, true));
        assert_ne!(session_uuid(&a, true), session_uuid(&a, true));
        assert_ne!(
            session_uuid(&a, false),
            session_uuid(&SessionId("t".into()), false)
        );
        let s = session_uuid(&a, false);
        assert_ne!(line_uuid(&s, 0, 0), line_uuid(&s, 0, 1));
        assert_ne!(line_uuid(&s, 0, 0), line_uuid(&s, 1, 0));
    }
}
