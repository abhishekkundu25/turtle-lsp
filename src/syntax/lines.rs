//! Where a line ends: at `\n`, at `\r\n` (one line break) or at a lone
//! `\r`, as the lexers and `analysis::LineStarts` read it. Whoever asks
//! which line a byte is on, or where that line starts or ends, asks here.
//! Neither byte is part of a longer character, so a break's offset is a
//! character boundary.

/// Whether `b` is a byte of a line break.
pub(crate) fn is_break(b: u8) -> bool {
    matches!(b, b'\n' | b'\r')
}

/// Whether `text` holds a line break.
pub(crate) fn has_break(text: &str) -> bool {
    // Eight bytes at a time, with one test per word, as a search for one
    // byte does: both breaks are below 0x0E, and `below` is not zero when a
    // byte of the word is (a byte of 0x80 or more never sets it). Only such
    // a word, rare in text, is looked at byte by byte.
    const ONES: u64 = u64::from_ne_bytes([1; 8]);
    let below = |w: u64| w.wrapping_sub(ONES * 0x0E) & !w & (ONES << 7);
    let (words, rest) = text.as_bytes().as_chunks::<8>();
    let found = words
        .iter()
        .any(|w| below(u64::from_ne_bytes(*w)) != 0 && w.iter().any(|&b| is_break(b)));
    found || rest.iter().any(|&b| is_break(b))
}

/// Where the line that byte `at` of `text` is on starts.
pub(crate) fn line_start(text: &str, at: usize) -> usize {
    let before = &text.as_bytes()[..at];
    before
        .iter()
        .rposition(|&b| is_break(b))
        .map_or(0, |i| i + 1)
}

/// Where the content of the line that byte `at` of `text` is on ends:
/// before its line break.
pub(crate) fn line_end(text: &str, at: usize) -> usize {
    let after = &text.as_bytes()[at..];
    let end = after.iter().position(|&b| is_break(b));
    end.map_or(text.len(), |i| at + i)
}

/// The line breaks of `text`.
pub(crate) fn count(text: &str) -> usize {
    let b = text.as_bytes();
    (1..=b.len())
        .filter(|&x| is_break(b[x - 1]) && starts_line(b, x))
        .count()
}

/// The line end `text` uses: that of its first line break, `\n` for a text
/// without one.
pub(crate) fn eol(text: &str) -> &'static str {
    match &text.as_bytes()[line_end(text, 0)..] {
        [b'\r', b'\n', ..] => "\r\n",
        [b'\r', ..] => "\r",
        _ => "\n",
    }
}

/// Whether a line starts at byte `x` of the text `b`: after a `\n`, or
/// after a `\r` that no `\n` follows.
pub(crate) fn starts_line(b: &[u8], x: usize) -> bool {
    match b.get(x.wrapping_sub(1)) {
        Some(b'\n') => true,
        Some(b'\r') => b.get(x) != Some(&b'\n'),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_ends_at_lf_crlf_and_a_lone_cr() {
        let text = "ab\r\ncd\re\n\nf";
        assert_eq!(count(text), 4);
        assert_eq!(count(""), 0);
        // A break at each place of a text of each length, among bytes one
        // bit away from a break's.
        let plain = "\u{b}\u{c}\u{e}\u{8}\u{0}\t\u{1a}\u{1d}é\u{2028}".repeat(3);
        for (len, _) in plain.char_indices() {
            assert!(!has_break(&plain[..len]), "{len}");
            for (at, _) in plain[..len].char_indices() {
                for end in ["\n", "\r"] {
                    let text = format!("{}{end}{}", &plain[..at], &plain[at..len]);
                    assert!(has_break(&text), "{len} {at} {end:?}");
                }
            }
        }
        // `cd` is bytes 4 and 5.
        assert_eq!((line_start(text, 5), line_end(text, 4)), (4, 6));
        assert_eq!((line_start(text, 1), line_end(text, 0)), (0, 2));
        assert_eq!((line_start(text, 11), line_end(text, 10)), (10, 11));
        let starts: Vec<usize> = (0..=text.len())
            .filter(|&x| starts_line(text.as_bytes(), x))
            .collect();
        assert_eq!(starts, [4, 7, 9, 10]);
        assert_eq!(
            [eol(text), eol("a\rb\n"), eol("a\nb\r\n"), eol("ab")],
            ["\r\n", "\r", "\n", "\n"]
        );
    }
}
