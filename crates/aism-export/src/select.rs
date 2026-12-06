//! Chooses which messages and blocks an exporter writes. Shared by both formats.

use aism_core::{Block, Message, Session};

use crate::BranchSelection;

/// Messages to write, each with the blocks to write. A message left without
/// any block (for example, only thinking when thinking is off) is dropped.
pub(crate) fn included(
    session: &Session,
    branches: BranchSelection,
    thinking: bool,
) -> Vec<(&Message, Vec<&Block>)> {
    let messages: Box<dyn Iterator<Item = &Message> + '_> = match branches {
        BranchSelection::Active => Box::new(session.active_messages()),
        BranchSelection::All => Box::new(session.messages.iter()),
    };
    messages
        .map(|m| {
            let blocks = m
                .blocks
                .iter()
                .filter(|b| thinking || !matches!(b, Block::Thinking(_)))
                .collect::<Vec<_>>();
            (m, blocks)
        })
        .filter(|(_, blocks)| !blocks.is_empty())
        .collect()
}
