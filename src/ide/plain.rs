//! Markdown as plain text, for a client that does not read Markdown: the
//! hovers and completion documentation are written in Markdown once, and
//! [`plain`] turns an answer into plain text where the session hands it out.

use lsp_types::{MarkupContent, MarkupKind};

/// `content` as plain text, when it is Markdown.
pub(super) fn plain(content: &mut MarkupContent) {
    if content.kind == MarkupKind::Markdown {
        content.kind = MarkupKind::PlainText;
        content.value = plain_text(&content.value);
    }
}

/// `md`, Markdown as the answers write it, without its marks: emphasis,
/// strong and strike-through marks dropped where they pair up, code spans
/// as their text, a link as its text and its URL in parentheses, a
/// backslash escape as its character, a hard line break as a line break.
pub(super) fn plain_text(md: &str) -> String {
    md.split('\n')
        .map(|line| {
            let chars: Vec<char> = line.strip_suffix("  ").unwrap_or(line).chars().collect();
            plain_line(&chars)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain_line(s: &[char]) -> String {
    let mut out = String::new();
    // The closing marks of emphasis opened before, to leave out.
    let mut dropped = vec![false; s.len()];
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if dropped[i] {
            i += 1;
            continue;
        }
        match c {
            '\\' if s.get(i + 1).is_some_and(char::is_ascii_punctuation) => {
                out.push(s[i + 1]);
                i += 2;
            }
            '`' => {
                let n = run(s, i);
                match code_end(s, i) {
                    Some(end) => {
                        out.extend(&s[i + n..end - n]);
                        i = end;
                    }
                    None => {
                        out.extend(&s[i..i + n]);
                        i += n;
                    }
                }
            }
            '[' => match link(s, i) {
                Some((text_end, end)) => {
                    out.push_str(&plain_line(&s[i + 1..text_end]));
                    out.push_str(" (");
                    out.extend(&s[text_end + 2..end - 1]);
                    out.push(')');
                    i = end;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            '*' | '_' | '~' => {
                let n = run(s, i);
                let mark = c != '~' || n == 2;
                match mark.then(|| closer(s, i, n)).flatten() {
                    Some(j) => dropped[j..j + n].fill(true),
                    None => out.extend(&s[i..i + n]),
                }
                i += n;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The length of the run of `s[i]` at `i`.
fn run(s: &[char], i: usize) -> usize {
    s[i..].iter().take_while(|&&c| c == s[i]).count()
}

/// Where the code span that opens at `i` ends (past its closing run).
fn code_end(s: &[char], i: usize) -> Option<usize> {
    let n = run(s, i);
    let mut j = i + n;
    while j < s.len() {
        let m = if s[j] == '`' { run(s, j) } else { 1 };
        if s[j] == '`' && m == n {
            return Some(j + n);
        }
        j += m;
    }
    None
}

/// The link `[text](url)` at `i`: where its text ends (at `]`) and where it
/// ends (past `)`).
fn link(s: &[char], i: usize) -> Option<(usize, usize)> {
    let text_end = i + s[i..].iter().position(|&c| c == ']')?;
    if s.get(text_end + 1) != Some(&'(') {
        return None;
    }
    let end = text_end + 2 + s[text_end + 2..].iter().position(|&c| c == ')')?;
    Some((text_end, end + 1))
}

/// Where the run of `n` marks at `i` is closed, when it opens emphasis:
/// the first run of as many of the same marks after it that can close it,
/// past code spans and link targets.
fn closer(s: &[char], i: usize, n: usize) -> Option<usize> {
    if !opens(s, i, n) {
        return None;
    }
    let mut j = i + n;
    while j < s.len() {
        match s[j] {
            '`' => j = code_end(s, j).unwrap_or(j + 1),
            '[' => j = link(s, j).map_or(j + 1, |(_, end)| end),
            c if c == s[i] => {
                let m = run(s, j);
                if m == n && closes(s, j, n) {
                    return Some(j);
                }
                j += m;
            }
            _ => j += 1,
        }
    }
    None
}

/// CommonMark's flanking rules for the run of `n` marks at `i`: whether it
/// can open emphasis.
fn opens(s: &[char], i: usize, n: usize) -> bool {
    let (left, right) = flanking(s, i, n);
    left && (s[i] != '_' || !right || before(s, i).is_some_and(is_punct))
}

/// Whether the run of `n` marks at `i` can close emphasis.
fn closes(s: &[char], i: usize, n: usize) -> bool {
    let (left, right) = flanking(s, i, n);
    right && (s[i] != '_' || !left || s.get(i + n).copied().is_some_and(is_punct))
}

fn before(s: &[char], i: usize) -> Option<char> {
    i.checked_sub(1).map(|p| s[p])
}

fn is_punct(c: char) -> bool {
    c.is_ascii_punctuation() || (!c.is_alphanumeric() && !c.is_whitespace())
}

/// Whether the run is left-flanking and right-flanking.
fn flanking(s: &[char], i: usize, n: usize) -> (bool, bool) {
    let prev = before(s, i);
    let next = s.get(i + n).copied();
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let punct = |c: Option<char>| c.is_some_and(is_punct);
    let left = !space(next) && (!punct(next) || space(prev) || punct(prev));
    let right = !space(prev) && (!punct(prev) || space(next) || punct(next));
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_marks_go_and_the_words_stay() {
        for (md, plain) in [
            (
                "**ex:Pump** · rdfs:Class  \n`<http://e.org/Pump>`",
                "ex:Pump · rdfs:Class\n<http://e.org/Pump>",
            ),
            (
                "Moves *water* with `power`, see [docs](http://e.org/docs).",
                "Moves water with power, see docs (http://e.org/docs).",
            ),
            (
                "_Described in [my_onto.ttl:2](file:///w/my_onto.ttl#L2)_",
                "Described in my_onto.ttl:2 (file:///w/my_onto.ttl#L2)",
            ),
            (
                "**ex:** → `<http://e.org/>`  \n_from the `@context` of x_",
                "ex: → <http://e.org/>\nfrom the @context of x",
            ),
            ("ex:Old ~~deprecated~~", "ex:Old deprecated"),
            (
                "- ex:A · _cax-sco_\n  - _and more steps_",
                "- ex:A · cax-sco\n  - and more steps",
            ),
            (
                "rdf:_3 and SELECT * WHERE a_b_c",
                "rdf:_3 and SELECT * WHERE a_b_c",
            ),
            ("``a `b` c`` and \\*not\\*", "a `b` c and *not*"),
            ("[not a link] and `unclosed", "[not a link] and `unclosed"),
        ] {
            assert_eq!(plain_text(md), plain, "{md}");
        }
    }
}
