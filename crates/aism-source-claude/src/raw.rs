//! Raw shapes of Claude Code transcript lines. Private to this crate.
//!
//! Every field is optional and unknown fields are ignored, so a new Claude Code
//! version does not make a line unreadable.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub(crate) struct RawLine {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub uuid: Option<String>,
    #[serde(rename = "parentUuid")]
    pub parent_uuid: Option<String>,
    pub timestamp: Option<String>,
    pub cwd: Option<String>,
    #[serde(rename = "gitBranch")]
    pub git_branch: Option<String>,
    #[serde(rename = "isMeta")]
    pub is_meta: Option<bool>,
    #[serde(rename = "isSidechain")]
    pub is_sidechain: Option<bool>,
    #[serde(rename = "requestId")]
    pub request_id: Option<String>,
    #[serde(rename = "aiTitle")]
    pub ai_title: Option<String>,
    /// Kept as a value: only conversation rows are interpreted further.
    pub message: Option<Value>,
}

impl RawLine {
    /// A row that belongs to the conversation: a user or assistant message that
    /// is neither internal (`isMeta`) nor from a sub-agent (`isSidechain`).
    pub fn is_conversation(&self) -> bool {
        matches!(self.kind.as_deref(), Some("user" | "assistant"))
            && self.is_meta != Some(true)
            && self.is_sidechain != Some(true)
            && self.message.is_some()
    }

    pub fn is_assistant(&self) -> bool {
        self.kind.as_deref() == Some("assistant")
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawMessage {
    pub id: Option<String>,
    pub model: Option<String>,
    pub content: Option<RawContent>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum RawContent {
    Text(String),
    Blocks(Vec<RawBlock>),
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawBlock {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub text: Option<String>,
    pub thinking: Option<String>,
    pub id: Option<String>,
    pub name: Option<String>,
    pub input: Option<Value>,
    pub tool_use_id: Option<String>,
    pub content: Option<Value>,
    pub is_error: Option<bool>,
}
