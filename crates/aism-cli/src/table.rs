//! A small text table whose last column is left unpadded, so wide
//! characters in titles cannot shift the other columns.

/// Terminal columns used by `c` (2 for common East Asian wide characters).
fn width(c: char) -> usize {
    match c as u32 {
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6 => 2,
        _ => 1,
    }
}

fn display_width(s: &str) -> usize {
    s.chars().map(width).sum()
}

fn pad(s: &str, w: usize, right_align: bool) -> String {
    let fill = " ".repeat(w.saturating_sub(display_width(s)));
    if right_align {
        format!("{fill}{s}")
    } else {
        format!("{s}{fill}")
    }
}

/// Replaces control characters with spaces and cuts to `max` characters.
pub fn clip(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() <= max {
        return flat;
    }
    let mut cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// Renders rows of four columns; the third is right-aligned.
pub fn render(header: [String; 4], rows: &[[String; 4]]) -> String {
    let all = || std::iter::once(&header).chain(rows.iter());
    let w: Vec<usize> = (0..3)
        .map(|i| all().map(|r| display_width(&r[i])).max().unwrap_or(0))
        .collect();
    let mut out = String::new();
    for r in all() {
        out.push_str(&format!(
            "{}  {}  {}  {}\n",
            pad(&r[0], w[0], false),
            pad(&r[1], w[1], false),
            pad(&r[2], w[2], true),
            r[3]
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_cuts_by_characters_and_flattens_control_chars() {
        assert_eq!(clip("abc", 5), "abc");
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(clip("あいうえお", 3), "あい…");
        assert_eq!(clip("a\nb\tc", 10), "a b c");
    }

    #[test]
    fn wide_headers_are_padded_by_display_width() {
        let t = render(
            ["ID".into(), "更新".into(), "件数".into(), "タイトル".into()],
            &[[
                "abcdef12".into(),
                "2026-02-01 00:00".into(),
                "5".into(),
                "t".into(),
            ]],
        );
        let lines: Vec<_> = t.lines().collect();
        // "更新" is 4 columns wide, so 12 spaces fill the 16-column field.
        assert!(lines[0].starts_with("ID        更新"), "{:?}", lines[0]);
        assert!(
            lines[1].starts_with("abcdef12  2026-02-01 00:00  "),
            "{:?}",
            lines[1]
        );
        assert!(lines[1].ends_with("  t"));
    }

    #[test]
    fn count_column_is_right_aligned() {
        let t = render(
            ["ID".into(), "U".into(), "N".into(), "T".into()],
            &[
                ["a".into(), "u".into(), "5".into(), "x".into()],
                ["b".into(), "u".into(), "123".into(), "y".into()],
            ],
        );
        let lines: Vec<_> = t.lines().collect();
        assert_eq!(lines[1], "a   u    5  x");
        assert_eq!(lines[2], "b   u  123  y");
    }
}
