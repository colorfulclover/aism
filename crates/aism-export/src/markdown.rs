//! Markdown output for reading.

use std::io::Write;

use aism_core::{Block, Branch, Exporter, Message, Result, Session};
use serde_json::Value;

use crate::labels::Labels;
use crate::text::{cut_chars, fence_for};
use crate::{BranchSelection, ExportOptions, ToolDetail, select};

/// Tool input and results are cut to this many characters in `ToolDetail::Summary`.
const SUMMARY_CHARS: usize = 500;

#[derive(Debug, Clone, Default)]
pub struct MarkdownExporter {
    options: ExportOptions,
}

impl MarkdownExporter {
    pub fn new(options: ExportOptions) -> Self {
        MarkdownExporter { options }
    }

    pub(crate) fn render(&self, session: &Session) -> String {
        let l = self.options.language.labels();
        let branches = self.options.branches.unwrap_or(BranchSelection::Active);
        let thinking = self.options.include_thinking.unwrap_or(false);
        let s = &session.summary;

        let mut out = format!("# {}\n\n", s.title.as_deref().unwrap_or(&s.id.0));
        out.push_str(&format!("- {}: {}\n", l.session, s.id.0));
        let mut line = |label: &str, value: Option<String>| {
            if let Some(v) = value {
                out.push_str(&format!("- {label}: {v}\n"));
            }
        };
        line(l.working_directory, s.cwd.clone());
        line(l.git_branch, s.git_branch.clone());
        line(l.started, s.started_at.map(|t| t.to_rfc3339()));
        line(l.updated, s.updated_at.map(|t| t.to_rfc3339()));
        line(l.messages, s.message_count.map(|n| n.to_string()));

        for (message, blocks) in select::included(session, branches, thinking) {
            out.push_str(&format!("\n## {}\n", heading(message, l)));
            if let Some(t) = message.timestamp {
                out.push_str(&format!("\n_{}_\n", t.to_rfc3339()));
            }
            for block in blocks {
                if let Some(text) = self.block(block, l) {
                    out.push('\n');
                    out.push_str(&text);
                }
            }
        }
        out
    }

    fn block(&self, block: &Block, l: &Labels) -> Option<String> {
        let detail = self.options.tool_detail;
        match block {
            Block::Text(t) => Some(format!("{}\n", t.trim_end_matches('\n'))),
            Block::Thinking(t) => {
                let mut s = format!("> **{}**\n", l.thinking);
                for line in t.trim_end_matches('\n').lines() {
                    if line.is_empty() {
                        s.push_str(">\n");
                    } else {
                        s.push_str(&format!("> {line}\n"));
                    }
                }
                Some(s)
            }
            Block::ToolUse { name, input, .. } => {
                let mut s = format!("**{}: {name}**\n", l.tool_call);
                if detail != ToolDetail::Omit {
                    s.push('\n');
                    s.push_str(&fenced(&pretty_json(input), "json", detail, l));
                }
                Some(s)
            }
            Block::ToolResult {
                content, is_error, ..
            } => {
                let mut s = if *is_error {
                    format!("**{} ({})**\n", l.tool_result, l.error)
                } else {
                    format!("**{}**\n", l.tool_result)
                };
                if detail != ToolDetail::Omit && !content.is_empty() {
                    s.push('\n');
                    s.push_str(&fenced(content, "", detail, l));
                }
                Some(s)
            }
            _ => None,
        }
    }
}

fn heading(message: &Message, l: &Labels) -> String {
    let mut h = l.role(message.role).to_string();
    if let Some(model) = &message.model {
        h.push_str(&format!(" ({model})"));
    }
    if message.branch == Branch::Abandoned {
        h.push_str(&format!(" ({})", l.abandoned_branch));
    }
    h
}

/// `text` in a code fence, cut in `Summary` mode, with a note after the fence if cut.
fn fenced(text: &str, language: &str, detail: ToolDetail, l: &Labels) -> String {
    let (shown, omitted) = match detail {
        ToolDetail::Summary => cut_chars(text, SUMMARY_CHARS),
        _ => (text, 0),
    };
    let shown = shown.trim_end_matches('\n');
    let fence = fence_for(shown);
    let mut s = format!("{fence}{language}\n{shown}\n{fence}\n");
    if omitted > 0 {
        s.push_str(&format!("\n_{}_\n", (l.more_characters)(omitted)));
    }
    s
}

fn pretty_json(input: &str) -> String {
    serde_json::from_str::<Value>(input)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| input.to_string())
}

impl Exporter for MarkdownExporter {
    fn format_name(&self) -> &str {
        "markdown"
    }

    fn export(&self, session: &Session, out: &mut dyn Write) -> Result<()> {
        out.write_all(self.render(session).as_bytes())?;
        Ok(())
    }
}
