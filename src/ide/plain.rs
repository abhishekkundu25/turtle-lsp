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
    let lines = md.split('\n').map(|line| {
        let mut s = line.trim_end_matches("  ").replace('`', "");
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
            && q > p + 1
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
        s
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
        ] {
            assert_eq!(plain_text(md), plain, "{md}");
        }
    }
}
