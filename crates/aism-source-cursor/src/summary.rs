//! Builds a `SessionSummary` from assembled messages and store metadata.

use std::time::{SystemTime, UNIX_EPOCH};

use aism_core::{Block, Message, Role, SessionId, SessionSummary, Timestamp};

use crate::text::title_from;

/// What a store knows about a conversation besides its messages.
#[derive(Default)]
pub(crate) struct Facts {
    pub title: Option<String>,
    pub started_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub cwd: Option<String>,
    pub mtime: Option<SystemTime>,
}

pub(crate) fn summarize(id: String, messages: &[Message], facts: Facts) -> SessionSummary {
    let mut s = SessionSummary::new(SessionId(id)).with_message_count(messages.len());
    if let Some(t) = facts.title.or_else(|| first_prompt_title(messages)) {
        s = s.with_title(t);
    }
    let first = messages.iter().find_map(|m| m.timestamp);
    let last = messages.iter().rev().find_map(|m| m.timestamp);
    let started = facts.started_at.or(first);
    if let Some(t) = started {
        s = s.with_started_at(t);
    }
    let updated = facts
        .updated_at
        .or(last)
        .or_else(|| facts.mtime.and_then(to_timestamp))
        .or(started);
    if let Some(t) = updated {
        s = s.with_updated_at(t);
    }
    if let Some(c) = facts.cwd {
        s = s.with_cwd(c);
    }
    s
}

fn to_timestamp(t: SystemTime) -> Option<Timestamp> {
    let millis = t.duration_since(UNIX_EPOCH).ok()?.as_millis();
    i64::try_from(millis).ok().map(Timestamp::from_unix_millis)
}

fn first_prompt_title(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .filter(|m| m.role == Role::User)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::Text(t) => title_from(t),
            _ => None,
        })
}
