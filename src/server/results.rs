//! The results of a background run (SHACL validation, reasoning) per
//! document, kept on the text as it changes.
//!
//! A run reads a snapshot of the workspace, and its results are shown until
//! the next run's; meanwhile the documents are edited. Each document's
//! results are kept with the text they are placed on and their bytes in it.
//! When the document is diagnosed on another text ([`Stored::follow`]), they
//! move with what the two texts share: a result before their difference
//! stays, one after it moves by the change in length, and one the
//! difference touches is left out until the next run.

use crate::analysis::{Analysis, Encoding};
use crate::features::shacl_validate::ByUri;
use crate::knowledge::Source;
use crate::syntax::Span;
use rustc_hash::FxHashMap;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Stored {
    by_uri: ByUri,
    /// Per document with results: the text they are placed on, and the
    /// bytes of each in it.
    placed: FxHashMap<String, (Arc<str>, Vec<Span>)>,
}

impl Stored {
    /// The results per document, each on the text it was last diagnosed on.
    pub(super) fn by_uri(&self) -> &ByUri {
        &self.by_uri
    }

    /// Show `by_uri`, the results of a run over `docs`, as the latest:
    /// whether they differ from those shown, or are placed on another text.
    pub(super) fn set(
        &mut self,
        by_uri: ByUri,
        docs: &[(Source, Arc<Analysis>)],
        enc: Encoding,
    ) -> bool {
        let mut placed = FxHashMap::default();
        for (_, a) in docs.iter().filter(|(s, _)| *s != Source::External) {
            if let Some(found) = by_uri.get(&a.uri) {
                let offset = |p| a.offset(enc, p).unwrap_or(a.text.len() as u32);
                let span = |d: &lsp_types::Diagnostic| {
                    Span::new(offset(d.range.start), offset(d.range.end))
                };
                placed.insert(
                    a.uri.clone(),
                    (a.text.clone(), found.iter().map(span).collect()),
                );
            }
        }
        let on_shown = |(uri, (text, _)): (&String, &(Arc<str>, Vec<Span>))| {
            (self.placed.get(uri)).is_some_and(|(shown, _)| Arc::ptr_eq(shown, text))
        };
        let same = by_uri == self.by_uri && placed.iter().all(on_shown);
        (self.by_uri, self.placed) = (by_uri, placed);
        !same
    }

    /// Clear the results shown: whether there were any.
    pub(super) fn clear(&mut self) -> bool {
        self.placed.clear();
        let shown = !self.by_uri.is_empty();
        self.by_uri.clear();
        shown
    }

    /// Whether `uri` has results to move ([`Stored::follow`]).
    pub(super) fn places(&self, uri: &str) -> bool {
        self.placed.contains_key(uri)
    }

    /// The document `uri` is diagnosed on the text of `now`: move its
    /// results there.
    pub(super) fn follow(&mut self, uri: &str, now: &Analysis, enc: Encoding) {
        let (Some((text, spans)), Some(found)) =
            (self.placed.get_mut(uri), self.by_uri.get_mut(uri))
        else {
            return;
        };
        if Arc::ptr_eq(text, &now.text) {
            return;
        }
        let difference = Difference::between(text, &now.text);
        let mut before = std::mem::take(spans).into_iter();
        found.retain_mut(|d| {
            let Some((was, span)) = before.next().and_then(|s| Some((s, difference.moved(s)?)))
            else {
                return false;
            };
            // Before the difference, the lines and columns are those of
            // the old text; from it on, even bytes that did not move may
            // be on another line or column.
            if was.end as usize >= difference.start {
                d.range = now.range(enc, span);
            }
            spans.push(span);
            true
        });
        *text = now.text.clone();
    }
}

/// How one text became another: the smallest run of bytes of the old text,
/// `start..old_end`, that became another run, `start..new_end` of `new`.
/// What comes before is in both, and so is what comes after.
///
/// Two texts do not say where a run was inserted or deleted when it ends
/// as the text before it does: a line inserted above `ex:b` is as much
/// `new ...\nex:` inserted after its `ex:`. The run found is the last of
/// those places, and `slack` is how many bytes before it the first is.
struct Difference<'a> {
    start: usize,
    old_end: usize,
    new_end: usize,
    slack: usize,
    new: &'a [u8],
}

impl<'a> Difference<'a> {
    fn between(old: &str, new: &'a str) -> Difference<'a> {
        // Whole chunks are compared as slices, which is fast; then bytes.
        const CHUNK: usize = 1024;
        /// How many items both start with.
        fn shared<T: PartialEq>(
            a: impl IntoIterator<Item = T>,
            b: impl IntoIterator<Item = T>,
        ) -> usize {
            std::iter::zip(a, b).take_while(|(x, y)| x == y).count()
        }
        let (a, b) = (old.as_bytes(), new.as_bytes());
        let mut start = shared(a.as_chunks::<CHUNK>().0, b.as_chunks::<CHUNK>().0) * CHUNK;
        start += shared(&a[start..], &b[start..]);
        let (a, b) = (&a[start..], &b[start..]);
        let (x, y) = (a.as_rchunks::<CHUNK>().1, b.as_rchunks::<CHUNK>().1);
        let mut end = shared(x.iter().rev(), y.iter().rev()) * CHUNK;
        end += shared(
            a[..a.len() - end].iter().rev(),
            b[..b.len() - end].iter().rev(),
        );
        let (old_end, new_end) = (old.len() - end, new.len() - end);
        // An insertion or a deletion moves back while the byte it takes in
        // before it is the byte it leaves behind it.
        let (run, run_end) = match (old_end == start, new_end == start) {
            (true, false) => (new.as_bytes(), new_end),
            (false, true) => (old.as_bytes(), old_end),
            _ => (&[][..], 0),
        };
        let slack = (1..=start.min(CHUNK).min(run_end))
            .take_while(|j| run[start - j] == run[run_end - j])
            .count();
        Difference {
            start,
            old_end,
            new_end,
            slack,
            new: new.as_bytes(),
        }
    }

    /// Where the bytes `span` of the old text are in the new one; `None`
    /// when the difference touches them wherever it is placed. A span that
    /// ends where the difference starts, or starts where it ends, is touched
    /// unless white space (or the end of the text) is beside it now: a
    /// character typed against a name is part of the name. An empty span at
    /// the start is a notice on the document, and stays.
    fn moved(&self, span: Span) -> Option<Span> {
        let (lo, hi) = (span.start as usize, span.end as usize);
        let space = |at: Option<usize>| {
            at.and_then(|at| self.new.get(at))
                .is_none_or(u8::is_ascii_whitespace)
        };
        if hi < self.start || hi == 0 || (hi == self.start && space(Some(hi))) {
            return Some(span);
        }
        let (end, new_end) = (self.old_end - self.slack, self.new_end - self.slack);
        let to = |at: usize| (at - end + new_end) as u32;
        let after = lo > end || (lo == end && space((to(lo) as usize).checked_sub(1)));
        after.then(|| Span::new(to(lo), to(hi)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` without the `[` and `]` that mark one span in it, and the span.
    fn marked(text: &str) -> (String, Option<Span>) {
        let plain = text.replace(['[', ']'], "");
        let span = text
            .find('[')
            .map(|s| Span::new(s as u32, text.find(']').unwrap() as u32 - 1));
        (plain, span)
    }

    /// `old` and `new` each mark one span with `[` and `]` (`new` none when
    /// the result is left out): the span of `old` moves to that of `new`.
    #[test]
    fn a_result_moves_with_the_text_or_is_left_out_when_the_edit_touches_it() {
        for (old, new) in [
            // Before the difference, and after it.
            (
                "[ex:a] ex:p 1 .\nex:b ex:p 2 .\n",
                "[ex:a] ex:p 1 .\nex:b ex:p 22 .\n",
            ),
            (
                "ex:a ex:p 1 .\n[ex:b] ex:p 2 .\n",
                "# one\n# two\nex:a ex:p 1 .\n[ex:b] ex:p 2 .\n",
            ),
            ("ex:a ex:p 1 .\n[ex:b] ex:p 2 .\n", "[ex:b] ex:p 2 .\n"),
            ("# é\nex:a ex:p [\"v\"] .\n", "# è è\nex:a ex:p [\"v\"] .\n"),
            // The same text again, and nothing in common.
            ("ex:a [ex:p] 1 .\n", "ex:a [ex:p] 1 .\n"),
            ("ex:a [ex:p] 1 .\n", "<urn:x> <urn:y> 2 ;"),
            // Inside it, and over one of its ends.
            ("ex:a ex:p [\"value\"] .\n", "ex:a ex:p \"val ue\" .\n"),
            ("ex:a ex:p [\"value\"] .\n", "ex:a ex:p ue\" .\n"),
            ("ex:a ex:p [\"value\"] .\n", "ex:a ex:p \"val"),
            // Against it: part of the name, unless white space is between.
            ("ex:a [ex:p] 1 .\n", "ex:a ex:pq 1 .\n"),
            ("ex:a [ex:p] 1 .\n", "ex:a xex:p 1 .\n"),
            ("ex:a [ex:p] 1 .\n", "ex:a [ex:p]  1 .\n"),
            ("ex:a [ex:p] 1 .\n", "ex:a  [ex:p] 1 .\n"),
            ("ex:a ex:p [1]", "ex:a ex:p [1]\n"),
            ("[ex:a] ex:p 1 .\n", "# first\n[ex:a] ex:p 1 .\n"),
            ("[ex:a] ex:p 1 .\n", "x:ex:a ex:p 1 .\n"),
            // A statement inserted above, or a pair deleted before, that
            // starts as the name does.
            (
                "ex:a ex:p 1 .\n[ex:b] ex:p 2 .\n",
                "ex:a ex:p 1 .\nex:new ex:p 1 .\n[ex:b] ex:p 2 .\n",
            ),
            ("ex:a ex:q 2 ; [ex:p] 1 .\n", "ex:a [ex:p] 1 .\n"),
            // Where the texts do not say which of two it is, the first.
            ("ex:a ex:p 1 , [1] .\n", "ex:a ex:p 1 , [1] , 1 .\n"),
            // A notice on the document stays where it is.
            ("[]ex:a ex:p 1 .\n", "[]x:ex:a ex:p 1 .\n"),
        ] {
            let ((old, span), (new, expected)) = (marked(old), marked(new));
            let moved = Difference::between(&old, &new).moved(span.unwrap());
            assert_eq!(moved, expected, "{old:?} -> {new:?}");
            if let Some(m) = moved {
                let text = |t: &str, s: Span| t[s.start as usize..s.end as usize].to_string();
                assert_eq!(
                    text(&new, m),
                    text(&old, span.unwrap()),
                    "{old:?} -> {new:?}"
                );
            }
        }
    }

    /// Whatever one character of the text becomes (another of the same
    /// length in bytes too: a line break a space, `é` two letters, which
    /// moves no byte but changes the lines or the columns after it), a
    /// result kept has the range of its bytes in the new text.
    #[test]
    fn a_kept_result_has_the_range_of_its_bytes_in_the_new_text() {
        use crate::analysis::Encoding::{Utf8, Utf16};
        let text = "# 1\n# 2\nex:a \"é\" [ex:p] 1 .\nex:b ex:p 2 .\n";
        let (open, close) = (text.find('[').unwrap(), text.find(']').unwrap());
        let analysis =
            |text: &str| Arc::new(Analysis::new("u".into(), text, Arc::default(), false));
        let (mut kept, mut same_length) = (0, 0);
        for (at, c) in text
            .char_indices()
            .filter(|&(at, _)| at != open && at != close)
        {
            let others = match c {
                '\n' => &[" ", "", "\n\n", "x\n"][..],
                ' ' => &["\n", "", "  "],
                'é' => &["ab", "e", "éé"],
                _ => &["x", "", "\nx"],
            };
            for other in others {
                let edited = format!("{}{other}{}", &text[..at], &text[at + c.len_utf8()..]);
                let (old, span) = marked(text);
                let (new, expected) = marked(&edited);
                let (old, new) = (analysis(&old), analysis(&new));
                for enc in [Utf8, Utf16] {
                    let mut stored = Stored::default();
                    let d = lsp_types::Diagnostic {
                        range: old.range(enc, span.unwrap()),
                        ..Default::default()
                    };
                    let by_uri = FxHashMap::from_iter([("u".to_string(), vec![d])]);
                    stored.set(by_uri, &[(Source::Open, old.clone())], enc);
                    stored.follow("u", &new, enc);
                    let Some(d) = stored.by_uri()["u"].first() else {
                        continue;
                    };
                    let want = new.range(enc, expected.unwrap());
                    assert_eq!(d.range, want, "{edited:?} ({enc:?})");
                    kept += 1;
                    same_length += usize::from(other.len() == c.len_utf8());
                }
            }
        }
        assert!(
            kept > 100 && same_length > 30,
            "{kept} kept, {same_length} same length"
        );
    }

    #[test]
    fn the_difference_of_long_texts_is_found_in_chunks_and_bytes() {
        let line = "ex:subject ex:predicate \"an object\" .\n";
        let old = line.repeat(200);
        for at in [0, 1, 1023, 1024, 1025, 4000, old.len() - 1, old.len()] {
            let mut new = old.clone();
            new.insert(at, 'é');
            let d = Difference::between(&old, &new);
            assert!(
                d.start <= at && at <= d.old_end,
                "{at}: {}..{}",
                d.start,
                d.old_end
            );
            assert_eq!(d.new_end - d.start, d.old_end - d.start + 2, "{at}");
            assert_eq!(old[..d.start], new[..d.start]);
            assert_eq!(old[d.old_end..], new[d.new_end..]);
            let back = Difference::between(&new, &old);
            assert_eq!(
                (back.start, back.old_end, back.new_end),
                (d.start, d.new_end, d.old_end)
            );
        }
    }
}
