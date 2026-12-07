//! Markdown, JSON and hand-over exporters for aism sessions, and a reader for the JSON.
//!
//! Each exporter implements [`aism_core::Exporter`] and keeps its own settings
//! ([`ExportOptions`]). Defaults differ by format (ADR-0007): Markdown is meant for
//! reading, JSON for backup and hand-over.

mod handoff;
mod json;
mod json_read;
mod labels;
mod markdown;
mod select;
mod text;

pub use handoff::HandoffExporter;
pub use json::JsonExporter;
pub use json_read::read_json;
pub use labels::Language;
pub use markdown::MarkdownExporter;

/// Which branches of a conversation to write (ADR-0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BranchSelection {
    /// Only what the user sees. Messages left behind by a rewind are left out.
    Active,
    /// Everything. Abandoned messages are marked.
    All,
}

/// How much of a tool call and its result to write. Applies to Markdown only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ToolDetail {
    /// Only the tool name and whether a result exists.
    Omit,
    /// Input and result cut to a readable length.
    #[default]
    Summary,
    /// Everything.
    Full,
}

/// Settings of an exporter. Unset values use the default of the format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExportOptions {
    /// Markdown: `Active`. JSON: `All`.
    pub branches: Option<BranchSelection>,
    /// Markdown: `false`. JSON: `true`.
    pub include_thinking: Option<bool>,
    /// Markdown only. JSON always carries the full tool data.
    pub tool_detail: ToolDetail,
    /// Markdown only. Labels and headings; JSON keys never change.
    pub language: Language,
}

impl ExportOptions {
    pub fn with_branches(mut self, branches: BranchSelection) -> Self {
        self.branches = Some(branches);
        self
    }

    pub fn with_include_thinking(mut self, include: bool) -> Self {
        self.include_thinking = Some(include);
        self
    }

    pub fn with_tool_detail(mut self, detail: ToolDetail) -> Self {
        self.tool_detail = detail;
        self
    }

    pub fn with_language(mut self, language: Language) -> Self {
        self.language = language;
        self
    }
}
