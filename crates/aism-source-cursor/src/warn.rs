//! Helpers that keep warnings short: a cap per session and once-per-kind.

use std::collections::HashSet;

use aism_core::{Warning, WarningCode};

const CAP: usize = 20;

/// Keeps the first `CAP` warnings and counts the rest.
pub(crate) struct Capped {
    shown: usize,
    extra: usize,
    label: String,
}

impl Capped {
    pub(crate) fn new(label: impl Into<String>) -> Self {
        Capped {
            shown: 0,
            extra: 0,
            label: label.into(),
        }
    }

    pub(crate) fn push(&mut self, out: &mut Vec<Warning>, warning: Warning) {
        if self.shown < CAP {
            self.shown += 1;
            out.push(warning);
        } else {
            self.extra += 1;
        }
    }

    pub(crate) fn finish(self, out: &mut Vec<Warning>) {
        if self.extra > 0 {
            let n = self.extra.to_string();
            out.push(
                Warning::coded(
                    WarningCode::MoreBrokenLines,
                    vec![n.clone()],
                    format!("{n} more problems were skipped"),
                )
                .at(self.label),
            );
        }
    }
}

/// Reports an unknown kind once per session.
pub(crate) struct UnknownKinds {
    seen: HashSet<String>,
    label: String,
}

impl UnknownKinds {
    pub(crate) fn new(label: impl Into<String>) -> Self {
        UnknownKinds {
            seen: HashSet::new(),
            label: label.into(),
        }
    }

    pub(crate) fn report(&mut self, out: &mut Vec<Warning>, source: &str, kind: &str) {
        if self.seen.insert(kind.to_string()) {
            out.push(
                Warning::coded(
                    WarningCode::UnknownStepKind,
                    vec![source.to_string(), kind.to_string()],
                    format!("skipped a step of unknown kind: {source}/{kind}"),
                )
                .at(self.label.clone()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capped_keeps_twenty_and_summarizes_the_rest() {
        let mut out = Vec::new();
        let mut c = Capped::new("x");
        for i in 0..23 {
            c.push(&mut out, Warning::new(format!("w{i}")));
        }
        assert_eq!(out.len(), 20);
        c.finish(&mut out);
        assert_eq!(out.len(), 21);
        assert_eq!(out[20].code, WarningCode::MoreBrokenLines);
        assert_eq!(out[20].args, ["3"]);
    }

    #[test]
    fn capped_adds_nothing_when_under_the_cap() {
        let mut out = Vec::new();
        let mut c = Capped::new("x");
        c.push(&mut out, Warning::new("a"));
        c.finish(&mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn unknown_kind_is_reported_once_per_kind() {
        let mut out = Vec::new();
        let mut u = UnknownKinds::new("s");
        u.report(&mut out, "cursor", "a");
        u.report(&mut out, "cursor", "a");
        u.report(&mut out, "cursor", "b");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].args, ["cursor", "a"]);
    }
}
