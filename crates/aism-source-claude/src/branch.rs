//! Finds conversation rows that are not on the active branch (ADR-0006).
//!
//! The rows are only identified. The caller marks them and keeps them in order.

use std::collections::{HashMap, HashSet};

use crate::raw::RawLine;
use crate::reader::Row;

/// Line numbers of the conversation rows left behind by a rewind.
pub(crate) fn off_branch_rows(rows: &[Row]) -> HashSet<usize> {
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
        return HashSet::new();
    };

    let mut path: HashSet<&str> = HashSet::new();
    let mut current = last.uuid.as_deref();
    while let Some(uuid) = current {
        if !path.insert(uuid) {
            break; // a cycle: stop instead of looping forever
        }
        current = by_uuid.get(uuid).and_then(|r| r.parent_uuid.as_deref());
    }

    rows.iter()
        .filter(|row| row.raw.is_conversation())
        .filter(|row| {
            let r = &row.raw;
            match r.uuid.as_deref() {
                None => false,
                Some(uuid) => {
                    !path.contains(uuid)
                        && !(only_tool_results(r)
                            && r.parent_uuid.as_deref().is_some_and(|p| path.contains(p)))
                }
            }
        })
        .map(|row| row.line)
        .collect()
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
