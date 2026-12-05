//! Builds a `SessionSummary` from assembled messages.

use std::time::{SystemTime, UNIX_EPOCH};

use aism_core::{Block, Branch, Message, Role, SessionId, SessionSummary, Timestamp};

use crate::assemble::Assembled;

const TITLE_MAX_CHARS: usize = 80;

pub(crate) fn summarize(
    id: SessionId,
    asm: &Assembled,
    title: Option<String>,
    mtime: Option<SystemTime>,
) -> SessionSummary {
    let active = || asm.messages.iter().filter(|m| m.branch == Branch::Active);
    let mut s = SessionSummary::new(id).with_message_count(active().count());
    if let Some(t) = title {
        s = s.with_title(t);
    }
    if let Some(t) = active().find_map(|m| m.timestamp) {
        s = s.with_started_at(t);
    }
    let updated = asm
        .messages
        .iter()
        .rev()
        .filter(|m| m.branch == Branch::Active)
        .find_map(|m| m.timestamp)
        .or_else(|| mtime.and_then(to_timestamp));
    if let Some(t) = updated {
        s = s.with_updated_at(t);
    }
    if let Some(c) = &asm.cwd {
        s = s.with_cwd(c.clone());
    }
    if let Some(b) = &asm.git_branch {
        s = s.with_git_branch(b.clone());
    }
    s
}

fn to_timestamp(t: SystemTime) -> Option<Timestamp> {
    let millis = t.duration_since(UNIX_EPOCH).ok()?.as_millis();
    i64::try_from(millis).ok().map(Timestamp::from_unix_millis)
}

/// First non-empty line of the first user text, cut to a readable length.
pub(crate) fn first_prompt_title(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .filter(|m| m.role == Role::User && m.branch == Branch::Active)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::Text(t) => t.lines().map(str::trim).find(|l| !l.is_empty()),
            _ => None,
        })
        .map(|line| line.chars().take(TITLE_MAX_CHARS).collect())
}
