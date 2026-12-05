use std::time::SystemTime;

/// Identifier of a session, unique within one source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(pub String);

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    System,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

/// Lightweight description of a session, used for listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: SessionId,
    pub title: Option<String>,
    pub updated_at: Option<SystemTime>,
}

/// A full session with its messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub summary: SessionSummary,
    pub messages: Vec<Message>,
}
