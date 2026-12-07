//! Text to paste into another AI tool so it can pick up a conversation.
//!
//! It is the Markdown record with a short instruction in front. aism does not
//! summarise: that needs a model, and aism sends nothing anywhere.

use std::io::Write;

use aism_core::{Exporter, Result, Session};

use crate::BranchSelection;
use crate::{ExportOptions, MarkdownExporter, select};

#[derive(Debug, Clone, Default)]
pub struct HandoffExporter {
    options: ExportOptions,
    max_chars: Option<usize>,
}

impl HandoffExporter {
    /// The options work as for Markdown (the defaults are the same).
    pub fn new(options: ExportOptions) -> Self {
        HandoffExporter {
            options,
            max_chars: None,
        }
    }

    /// Limits the length in characters. The earliest messages are left out,
    /// and a note says how many. The newest message is always kept.
    pub fn with_max_chars(mut self, max: usize) -> Self {
        self.max_chars = Some(max);
        self
    }

    fn compose(&self, session: &Session, dropped: usize) -> String {
        let l = self.options.language.labels();
        let markdown = MarkdownExporter::new(self.options.clone());
        let mut out = format!("{}\n\n", l.handoff_intro);
        if dropped > 0 {
            let max = self.max_chars.unwrap_or(0);
            out.push_str(&format!("> {}\n\n", (l.handoff_omitted)(dropped, max)));
        }
        out.push_str(&markdown.render(&without_first(session, &self.options, dropped)));
        out
    }
}

/// The session without its first `n` included messages.
fn without_first(session: &Session, options: &ExportOptions, n: usize) -> Session {
    if n == 0 {
        return session.clone();
    }
    let branches = options.branches.unwrap_or(BranchSelection::Active);
    let thinking = options.include_thinking.unwrap_or(false);
    let included = select::included(session, branches, thinking);
    let dropped: Vec<*const aism_core::Message> = included
        .iter()
        .take(n)
        .map(|(m, _)| *m as *const aism_core::Message)
        .collect();
    let messages = session
        .messages
        .iter()
        .filter(|m| !dropped.contains(&(*m as *const aism_core::Message)))
        .cloned()
        .collect();
    Session::new(session.summary.clone(), messages)
}

impl Exporter for HandoffExporter {
    fn format_name(&self) -> &str {
        "handoff"
    }

    fn export(&self, session: &Session, out: &mut dyn Write) -> Result<()> {
        let mut dropped = 0;
        if let Some(max) = self.max_chars {
            let branches = self.options.branches.unwrap_or(BranchSelection::Active);
            let thinking = self.options.include_thinking.unwrap_or(false);
            let count = select::included(session, branches, thinking).len();
            let fits = |k: usize| self.compose(session, k).chars().count() <= max;
            // The smallest number of dropped messages that fits, keeping the newest one.
            let (mut lo, mut hi) = (0, count.saturating_sub(1));
            while lo < hi {
                let mid = (lo + hi) / 2;
                if fits(mid) {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            dropped = lo;
        }
        out.write_all(self.compose(session, dropped).as_bytes())?;
        Ok(())
    }
}
