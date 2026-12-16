//! Markdown as plain text, for a client that does not read Markdown. The
//! answers are written in Markdown once, by the hover and completion
//! builders; [`plain`] removes the marks those builders write (see
//! [`plain_text`]) where the session hands an answer out.

use lsp_types::{MarkupContent, MarkupKind};

/// `content` as plain text, when it is Markdown.
pub(super) fn plain(content: &mut MarkupContent) {
    if content.kind == MarkupKind::Markdown {
        content.kind = MarkupKind::PlainText;
        content.value = plain_text(&content.value);
    }
}

/// `md` without the marks the builders write: `**` (strong), `~~`
/// (deprecated), backticks (IRIs and code), `_` from a word's start around
/// the rest of a line (notes, origins, rules) or a label that ends in `:`
/// (the types of the built-in vocabulary), `[text](url)` (a place, as
/// its text and its URL), and two spaces before a line break. The builders
/// write no other mark, so `_` and `*` inside a name stay as they are.
pub(super) fn plain_text(md: &str) -> String {
    // A character escaped in free text (a label, a comment) is no mark: it
    // is kept aside, in the private use area, while the marks go.
    const KEPT: u32 = 0xF_0000;
    let lines = md.split('\n').map(|line| {
        let mut chars = line.chars().peekable();
        let mut s = String::with_capacity(line.len());
        while let Some(c) = chars.next() {
            match chars.peek() {
                Some(&n) if c == '\\' && n.is_ascii_punctuation() => {
                    s.extend(char::from_u32(KEPT + n as u32));
                    chars.next();
                }
                _ => s.push(c),
            }
        }
        let mut s = s.trim_end_matches("  ").replace('`', "");
        s = s.replace("**", "").replace("~~", "");
        let b = s.as_bytes();
        let open = (0..b.len()).find(|&p| b[p] == b'_' && (p == 0 || b[p - 1] == b' '));
        // At the end of the line, or after a label (`_From ...:_ names`).
        let close = if s.ends_with('_') {
            Some(s.len() - 1)
        } else {
            s.find(":_ ").map(|q| q + 1)
        };
        if let (Some(p), Some(q)) = (open, close)
            && q > p
        {
            s = format!("{}{}{}", &s[..p], &s[p + 1..q], &s[q + 1..]);
        }
        while let Some((open, mid, close)) = s
            .find("](")
            .and_then(|mid| Some((s[..mid].rfind('[')?, mid, mid + s[mid..].find(')')?)))
        {
            s = format!(
                "{}{} ({}){}",
                &s[..open],
                &s[open + 1..mid],
                &s[mid + 2..close],
                &s[close + 1..]
            );
        }
        s.chars()
            .map(|c| match c as u32 {
                k @ KEPT..=0xF_007F => char::from_u32(k - KEPT).unwrap_or(c),
                _ => c,
            })
            .collect::<String>()
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builders_marks_go_and_names_stay() {
        for (md, plain) in [
            (
                "**ex:Pump** · rdfs:Class  \n`<http://e.org/Pump>`",
                "ex:Pump · rdfs:Class\n<http://e.org/Pump>",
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
            ("[not a link] and _", "[not a link] and _"),
            (
                "- _From the built-in vocabulary:_ rdf:_3, ex:a_b",
                "- From the built-in vocabulary: rdf:_3, ex:a_b",
            ),
            // The other lines of hover's Inferred section and its notes.
            (
                "\n\n**Inferred:** _reasoning is running_",
                "\n\nInferred: reasoning is running",
            ),
            (
                "- **ex:A** · _no proof found_\n- **ex:B** · _proof search stopped at its time limit_",
                "- ex:A · no proof found\n- ex:B · proof search stopped at its time limit",
            ),
            (
                "- **ex:C19**\n- _and 5 more_\n\n_The proof is still being worked out; hover again._",
                "- ex:C19\n- and 5 more\n\nThe proof is still being worked out; hover again.",
            ),
            (
                "\n\n_TurbOWL inferred more than 5 triples (`turtle.reasoning.maxTriples`): \
                 only those were read, so this list may be incomplete._",
                "\n\nTurbOWL inferred more than 5 triples (turtle.reasoning.maxTriples): \
                 only those were read, so this list may be incomplete.",
            ),
            (
                "\n\n_From the my_onto vocabulary_\n  - `ex:b a ex:B` · _base_",
                "\n\nFrom the my_onto vocabulary\n  - ex:b a ex:B · base",
            ),
            ("__", ""),
            // Escaped free text is shown as written.
            (
                "**A\\]\\(x\\)**\n\na\\_b\\_c \\*x\\*\n\\# h\n1\\. one \\`c\\`",
                "A](x)\n\na_b_c *x*\n# h\n1. one `c`",
            ),
        ] {
            assert_eq!(plain_text(md), plain, "{md}");
        }
    }
}
