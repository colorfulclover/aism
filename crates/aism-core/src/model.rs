use crate::Timestamp;

/// Identifier of a session, unique within one source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(pub String);

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    User,
    Assistant,
    System,
    Tool,
}

/// Whether a message is on the branch the user sees, or was left behind by a rewind.
///
/// Tools without branches always report [`Branch::Active`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Branch {
    #[default]
    Active,
    Abandoned,
}

/// One piece of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Block {
    Text(String),
    Thinking(String),
    ToolUse {
        id: String,
        name: String,
        /// The tool input as JSON text. The core does not interpret it.
        input: String,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Message {
    pub role: Role,
    pub blocks: Vec<Block>,
    pub timestamp: Option<Timestamp>,
    pub model: Option<String>,
    pub branch: Branch,
}

impl Message {
    pub fn new(role: Role, blocks: Vec<Block>) -> Self {
        Message {
            role,
            blocks,
            timestamp: None,
            model: None,
            branch: Branch::Active,
        }
    }

    /// A message made of a single text block.
    pub fn text(role: Role, text: impl Into<String>) -> Self {
        Message::new(role, vec![Block::Text(text.into())])
    }

    pub fn with_timestamp(mut self, timestamp: Timestamp) -> Self {
        self.timestamp = Some(timestamp);
        self
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    pub fn with_branch(mut self, branch: Branch) -> Self {
        self.branch = branch;
        self
    }
}

/// Lightweight description of a session, used for listing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SessionSummary {
    pub id: SessionId,
    pub title: Option<String>,
    pub started_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    /// Number of messages on the active branch.
    pub message_count: Option<usize>,
}

impl SessionSummary {
    pub fn new(id: SessionId) -> Self {
        SessionSummary {
            id,
            title: None,
            started_at: None,
            updated_at: None,
            cwd: None,
            git_branch: None,
            message_count: None,
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_started_at(mut self, t: Timestamp) -> Self {
        self.started_at = Some(t);
        self
    }

    pub fn with_updated_at(mut self, t: Timestamp) -> Self {
        self.updated_at = Some(t);
        self
    }

    pub fn with_cwd(mut self, cwd: impl Into<String>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn with_git_branch(mut self, branch: impl Into<String>) -> Self {
        self.git_branch = Some(branch.into());
        self
    }

    pub fn with_message_count(mut self, n: usize) -> Self {
        self.message_count = Some(n);
        self
    }
}

/// A full session with its messages.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Session {
    pub summary: SessionSummary,
    pub messages: Vec<Message>,
}

impl Session {
    pub fn new(summary: SessionSummary, messages: Vec<Message>) -> Self {
        Session { summary, messages }
    }

    /// The messages on the branch the user sees, in their original order.
    pub fn active_messages(&self) -> impl Iterator<Item = &Message> {
        self.messages.iter().filter(|m| m.branch == Branch::Active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_message_has_one_text_block() {
        let m = Message::text(Role::User, "hi");
        assert_eq!(m.blocks, vec![Block::Text("hi".into())]);
        assert!(m.timestamp.is_none() && m.model.is_none());
    }

    #[test]
    fn builders_set_optional_fields() {
        let t = Timestamp::from_unix_millis(5);
        let m = Message::text(Role::Assistant, "x")
            .with_timestamp(t)
            .with_model("m");
        assert_eq!((m.timestamp, m.model.as_deref()), (Some(t), Some("m")));

        let s = SessionSummary::new(SessionId("1".into()))
            .with_title("t")
            .with_cwd("/w")
            .with_git_branch("main")
            .with_message_count(2)
            .with_started_at(t)
            .with_updated_at(t);
        assert_eq!(s.title.as_deref(), Some("t"));
        assert_eq!(
            (s.cwd.as_deref(), s.git_branch.as_deref(), s.message_count),
            (Some("/w"), Some("main"), Some(2))
        );
    }

    #[test]
    fn tool_blocks_hold_their_fields() {
        let b = Block::ToolResult {
            tool_use_id: "a".into(),
            content: "ok".into(),
            is_error: false,
        };
        assert!(matches!(
            b,
            Block::ToolResult {
                is_error: false,
                ..
            }
        ));
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn messages_are_active_by_default() {
        assert_eq!(Branch::default(), Branch::Active);
        assert_eq!(Message::text(Role::User, "hi").branch, Branch::Active);
    }

    #[test]
    fn active_messages_skip_abandoned_ones_and_keep_order() {
        let messages = vec![
            Message::text(Role::User, "one"),
            Message::text(Role::Assistant, "old").with_branch(Branch::Abandoned),
            Message::text(Role::User, "two"),
        ];
        let s = Session::new(SessionSummary::new(SessionId("s".into())), messages);
        let texts: Vec<_> = s.active_messages().map(|m| m.blocks.clone()).collect();
        assert_eq!(
            texts,
            vec![
                vec![Block::Text("one".into())],
                vec![Block::Text("two".into())]
            ]
        );
        assert_eq!(s.messages.len(), 3, "nothing is removed from the session");
    }
}
