//! Detects conversation rows that are not on the active branch.
//!
//! The rows are only counted. Removing them waits for real rewind samples.

use std::collections::{HashMap, HashSet};

use crate::raw::RawLine;
use crate::reader::Row;

pub(crate) fn count_off_branch(rows: &[Row]) -> usize {
    let by_uuid: HashMap<&str, &RawLine> = rows
        .iter()
        .filter_map(|r| r.raw.uuid.as_deref().map(|u| (u, &r.raw)))
        .collect();
    let conversation: Vec<&RawLine> = rows
        .iter()
        .map(|r| &r.raw)
        .filter(|r| r.is_conversation())
        .collect();
    let Some(last) = conversation.last() else {
        return 0;
    };

    let mut path: HashSet<&str> = HashSet::new();
    let mut current = last.uuid.as_deref();
    while let Some(uuid) = current {
        if !path.insert(uuid) {
            break; // a cycle: stop instead of looping forever
        }
        current = by_uuid.get(uuid).and_then(|r| r.parent_uuid.as_deref());
    }

    conversation
        .iter()
        .filter(|r| match r.uuid.as_deref() {
            None => false,
            Some(uuid) => {
                !path.contains(uuid)
                    && !(only_tool_results(r)
                        && r.parent_uuid.as_deref().is_some_and(|p| path.contains(p)))
            }
        })
        .count()
}

/// A `user` row that carries nothing but tool results (one branch per parallel call).
fn only_tool_results(r: &RawLine) -> bool {
    r.kind.as_deref() == Some("user")
        && r.message
            .as_ref()
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_array())
            .is_some_and(|items| {
                !items.is_empty()
                    && items
                        .iter()
                        .all(|i| i.get("type").and_then(|t| t.as_str()) == Some("tool_result"))
            })
}
