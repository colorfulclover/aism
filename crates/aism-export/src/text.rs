//! Small text helpers shared by the exporters.

/// A code fence one backtick longer than any run of backticks inside `text` (at least 3).
pub(crate) fn fence_for(text: &str) -> String {
    let (mut longest, mut run) = (0usize, 0usize);
    for c in text.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat(longest.max(2) + 1)
}

/// The first `limit` characters of `s` and the number of characters left out.
pub(crate) fn cut_chars(s: &str, limit: usize) -> (&str, usize) {
    match s.char_indices().nth(limit) {
        Some((i, _)) => (&s[..i], s[i..].chars().count()),
        None => (s, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_is_longer_than_any_backtick_run() {
        assert_eq!(fence_for("plain"), "```");
        assert_eq!(fence_for("a `b` c"), "```");
        assert_eq!(fence_for("a ``` b"), "````");
        assert_eq!(fence_for("`````"), "``````");
    }

    #[test]
    fn cuts_on_character_boundaries() {
        assert_eq!(cut_chars("abc", 5), ("abc", 0));
        assert_eq!(cut_chars("abc", 3), ("abc", 0));
        assert_eq!(cut_chars("あいうえお", 2), ("あい", 3));
        assert_eq!(cut_chars("", 0), ("", 0));
    }
}
