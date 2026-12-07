//! Small text helpers: user-query tags, titles, file URIs, epoch values.

use aism_core::Timestamp;

const TITLE_MAX_CHARS: usize = 80;
const OPEN: &str = "<user_query>";
const CLOSE: &str = "</user_query>";

/// The trimmed, non-empty contents of every `<user_query>…</user_query>`.
pub(crate) fn user_query_segments(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let after = &rest[start + OPEN.len()..];
        let Some(end) = after.find(CLOSE) else { break };
        let segment = after[..end].trim();
        if !segment.is_empty() {
            out.push(segment.to_string());
        }
        rest = &after[end + CLOSE.len()..];
    }
    out
}

/// First non-empty line, cut to a readable length.
pub(crate) fn title_from(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(TITLE_MAX_CHARS).collect())
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The path of a `file://` URI, decoded. Other schemes give `None`.
pub(crate) fn file_uri_path(uri: &str) -> Option<String> {
    uri.strip_prefix("file://").map(percent_decode)
}

/// Epoch milliseconds. A value below 10^11 is taken as seconds (the unit of
/// the CLI `createdAt` is not documented).
pub(crate) fn from_epoch(n: i64) -> Timestamp {
    if n.abs() < 100_000_000_000 {
        Timestamp::from_unix_millis(n.saturating_mul(1000))
    } else {
        Timestamp::from_unix_millis(n)
    }
}

/// A conversation id names a row or a directory, never a path.
pub(crate) fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_segments_are_unwrapped_in_order() {
        let t = "<timestamp>x</timestamp>\n<user_query>\n first \n</user_query><user_query>  </user_query><user_query>second</user_query>";
        assert_eq!(user_query_segments(t), ["first", "second"]);
        assert!(user_query_segments("<user_info>x</user_info>").is_empty());
        assert!(user_query_segments("<user_query>open").is_empty());
    }

    #[test]
    fn title_is_first_line_cut_to_80_chars() {
        assert_eq!(title_from("\n  hello\nworld").as_deref(), Some("hello"));
        assert_eq!(title_from(&"a".repeat(100)).unwrap().chars().count(), 80);
        assert_eq!(title_from(" \n "), None);
    }

    #[test]
    fn file_uris_are_decoded_and_others_rejected() {
        assert_eq!(
            file_uri_path("file:///Users/a%20b/proj").as_deref(),
            Some("/Users/a b/proj")
        );
        assert_eq!(file_uri_path("vscode-remote://wsl+x/home"), None);
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%41"), "%zzA");
        assert_eq!(percent_decode("%41"), "A");
    }

    #[test]
    fn epoch_unit_is_guessed_from_magnitude() {
        assert_eq!(
            from_epoch(1_800_000_000_000).unix_millis(),
            1_800_000_000_000
        );
        assert_eq!(from_epoch(1_800_000_000).unix_millis(), 1_800_000_000_000);
    }

    #[test]
    fn ids_never_contain_separators() {
        assert!(is_safe_id("aa-1_B"));
        assert!(!is_safe_id("../x") && !is_safe_id("a/b") && !is_safe_id(""));
        assert!(!is_safe_id("a\0b"));
    }
}
