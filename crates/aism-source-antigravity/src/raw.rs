//! The shape of one `transcript_full.jsonl` row. Unknown keys are ignored.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(crate) struct RawRow {
    pub step_index: Option<i64>,
    pub source: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: Option<String>,
    pub created_at: Option<String>,
    pub content: Option<String>,
    pub error: Option<String>,
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub tool_calls: Option<Vec<RawToolCall>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawToolCall {
    pub name: Option<String>,
    pub args: Option<serde_json::Value>,
}
