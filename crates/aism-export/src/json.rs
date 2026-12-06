//! JSON output for backup and hand-over. The shape is `schema_version` 1.

use std::io::Write;

use aism_core::{Block, Branch, Error, Exporter, Result, Role, Session};
use serde::Serialize;
use serde_json::Value;

use crate::{BranchSelection, ExportOptions, select};

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Default)]
pub struct JsonExporter {
    options: ExportOptions,
}

impl JsonExporter {
    pub fn new(options: ExportOptions) -> Self {
        JsonExporter { options }
    }
}

#[derive(Serialize)]
struct Document<'a> {
    schema_version: u32,
    session: SessionDto<'a>,
    messages: Vec<MessageDto<'a>>,
}

#[derive(Serialize)]
struct SessionDto<'a> {
    id: &'a str,
    title: Option<&'a str>,
    cwd: Option<&'a str>,
    git_branch: Option<&'a str>,
    started_at: Option<String>,
    updated_at: Option<String>,
    message_count: Option<usize>,
}

#[derive(Serialize)]
struct MessageDto<'a> {
    index: usize,
    role: &'static str,
    timestamp: Option<String>,
    model: Option<&'a str>,
    branch: &'static str,
    blocks: Vec<BlockDto<'a>>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum BlockDto<'a> {
    Text {
        text: &'a str,
    },
    Thinking {
        text: &'a str,
    },
    ToolUse {
        id: &'a str,
        name: &'a str,
        input: Value,
    },
    ToolResult {
        tool_use_id: &'a str,
        content: &'a str,
        is_error: bool,
    },
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
        Role::System => "system",
        _ => "unknown",
    }
}

fn branch_name(branch: Branch) -> &'static str {
    match branch {
        Branch::Active => "active",
        Branch::Abandoned => "abandoned",
        _ => "unknown",
    }
}

fn block_dto(block: &Block) -> Option<BlockDto<'_>> {
    Some(match block {
        Block::Text(text) => BlockDto::Text { text },
        Block::Thinking(text) => BlockDto::Thinking { text },
        Block::ToolUse { id, name, input } => BlockDto::ToolUse {
            id,
            name,
            input: serde_json::from_str(input).unwrap_or_else(|_| Value::String(input.clone())),
        },
        Block::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => BlockDto::ToolResult {
            tool_use_id,
            content,
            is_error: *is_error,
        },
        _ => return None,
    })
}

impl Exporter for JsonExporter {
    fn format_name(&self) -> &str {
        "json"
    }

    fn export(&self, session: &Session, out: &mut dyn Write) -> Result<()> {
        let branches = self.options.branches.unwrap_or(BranchSelection::All);
        let thinking = self.options.include_thinking.unwrap_or(true);
        let s = &session.summary;
        let messages = select::included(session, branches, thinking)
            .into_iter()
            .enumerate()
            .map(|(index, (m, blocks))| MessageDto {
                index,
                role: role_name(m.role),
                timestamp: m.timestamp.map(|t| t.to_rfc3339()),
                model: m.model.as_deref(),
                branch: branch_name(m.branch),
                blocks: blocks.into_iter().filter_map(block_dto).collect(),
            })
            .collect();
        let document = Document {
            schema_version: SCHEMA_VERSION,
            session: SessionDto {
                id: &s.id.0,
                title: s.title.as_deref(),
                cwd: s.cwd.as_deref(),
                git_branch: s.git_branch.as_deref(),
                started_at: s.started_at.map(|t| t.to_rfc3339()),
                updated_at: s.updated_at.map(|t| t.to_rfc3339()),
                message_count: s.message_count,
            },
            messages,
        };
        serde_json::to_writer_pretty(&mut *out, &document).map_err(|e| Error::Io(e.into()))?;
        out.write_all(b"\n")?;
        Ok(())
    }
}
