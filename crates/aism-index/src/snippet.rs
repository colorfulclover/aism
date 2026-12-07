//! Cuts a short excerpt around the first match.

const CONTEXT: usize = 30;

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Position (in characters) of the earliest occurrence of any term, and its length.
fn first_match(chars: &[char], terms: &[String]) -> Option<(usize, usize)> {
    let folded: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
    terms
        .iter()
        .filter_map(|t| {
            let needle: Vec<char> = t.chars().map(fold).collect();
            if needle.is_empty() || needle.len() > folded.len() {
                return None;
            }
            (0..=folded.len() - needle.len())
                .find(|&i| folded[i..i + needle.len()] == needle[..])
                .map(|i| (i, needle.len()))
        })
        .min_by_key(|&(i, _)| i)
}

/// About 30 characters before and after the first match; newlines and runs
/// of spaces become one space; `…` marks a cut side.
pub(crate) fn make(body: &str, terms: &[String]) -> String {
    let chars: Vec<char> = body.chars().collect();
    let (pos, len) = first_match(&chars, terms).unwrap_or((0, 0));
    let start = pos.saturating_sub(CONTEXT);
    let end = (pos + len + CONTEXT).min(chars.len());
    let cut: String = chars[start..end].iter().collect();
    let flat = cut.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.push_str(&flat);
    if end < chars.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Vec<String> {
        vec![s.to_string()]
    }

    #[test]
    fn short_text_is_kept_whole() {
        assert_eq!(make("hello world", &t("world")), "hello world");
    }

    #[test]
    fn long_text_is_cut_on_both_sides_around_the_match() {
        let body = format!("{}NEEDLE{}", "a".repeat(100), "b".repeat(100));
        let s = make(&body, &t("needle"));
        assert_eq!(s, format!("…{}NEEDLE{}…", "a".repeat(30), "b".repeat(30)));
    }

    #[test]
    fn only_the_side_that_is_cut_gets_an_ellipsis() {
        let body = format!("NEEDLE{}", "b".repeat(100));
        assert_eq!(
            make(&body, &t("needle")),
            format!("NEEDLE{}…", "b".repeat(30))
        );
        let body = format!("{}NEEDLE", "a".repeat(100));
        assert_eq!(
            make(&body, &t("needle")),
            format!("…{}NEEDLE", "a".repeat(30))
        );
    }

    #[test]
    fn newlines_and_runs_of_spaces_become_one_space() {
        assert_eq!(make("one\n\n  two\tthree", &t("two")), "one two three");
    }

    #[test]
    fn japanese_is_cut_by_characters() {
        let body = format!("{}全文検索{}", "あ".repeat(50), "い".repeat(50));
        let s = make(&body, &t("検索"));
        assert_eq!(
            s,
            format!("…{}全文検索{}…", "あ".repeat(28), "い".repeat(30))
        );
    }

    #[test]
    fn the_earliest_of_several_terms_decides() {
        let body = format!("{}second{}first", "x".repeat(80), "y".repeat(80));
        let s = make(&body, &["first".to_string(), "second".to_string()]);
        assert!(s.contains("second") && !s.contains("first"), "{s}");
    }

    #[test]
    fn without_a_match_the_start_of_the_text_is_used() {
        let s = make(&"z".repeat(100), &t("nothing"));
        assert_eq!(s, format!("{}…", "z".repeat(30)));
    }
}
