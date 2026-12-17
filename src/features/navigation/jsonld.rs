//! Navigation on JSON-LD terms: a term or keyword alias, as used or as
//! defined in an `@context`, and the prefix part of a compact IRI. Uses and
//! definitions come from the document's [`SourceIndex`].
//!
//! [`SourceIndex`]: crate::jsonld::SourceIndex

use crate::analysis::{Analysis, Encoding};
use crate::jsonld::json::{self, TokenKind};
use crate::jsonld::loader::Bundled;
use crate::jsonld::rename;
use crate::jsonld::source::{DefId, Definition, Origin, UseKind};
use crate::jsonld::{ContextLoader, LoadError, RemoteDocument};
use crate::knowledge::{Knowledge, Source};
use crate::syntax::{Span, Syntax};
use crate::workspace::{file_key, normalize_uri, uri_to_path};
use lsp_types::{Location, TextEdit, Uri};
use std::collections::HashMap;
use std::sync::Arc;

/// The JSON-LD term under the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TermAt {
    pub(crate) definition: DefId,
    /// The text under the cursor: a use, a compact IRI's prefix part or a
    /// definition's key.
    pub(crate) span: Span,
    /// The cursor is on the definition's key.
    pub(crate) on_definition: bool,
}

/// The term (or alias) used or defined at `offset`, or the prefix term of a
/// compact IRI whose prefix part `offset` is on. `None` elsewhere, and in
/// documents other than JSON-LD.
pub(crate) fn term_at(a: &Analysis, offset: u32) -> Option<TermAt> {
    let ix = &a.source_index;
    if let Some(id) = ix.definition_at(offset) {
        return Some(TermAt {
            definition: id,
            span: ix.definition(id).key,
            on_definition: true,
        });
    }
    let u = ix.use_at(offset)?;
    let (definition, span) = match u.kind {
        UseKind::Term { definition } | UseKind::Alias { definition } => (definition, u.span),
        UseKind::Compact { prefix_len, prefix } if offset <= u.span.start + prefix_len => {
            (prefix, Span::new(u.span.start, u.span.start + prefix_len))
        }
        _ => return None,
    };
    Some(TermAt {
        definition,
        span,
        on_definition: false,
    })
}

/// The spans in `a` of the uses of definition `id`: the whole string of a
/// term or alias, the prefix part of a compact IRI. Then the places the
/// contexts of `a` write it. It is what a rename edits in `a`
/// ([`rename::term_edits`]): a string that is the term (a definition's
/// IRI, `@type`, `@nest`...), and, for a prefix, the prefix part of a
/// compact IRI in a string or a key, and of each use of a term defined by
/// such a key.
pub(crate) fn use_spans(a: &Analysis, id: DefId) -> impl Iterator<Item = Span> + '_ {
    let ix = &a.source_index;
    let d = ix.definition(id);
    // Asked only when a string has the term before its colon: most terms
    // have none.
    let is_prefix = ix.context_strings.iter().any(|c| c.prefix == Some(id))
        && rename::term_definition(ix, d).is_some_and(|t| t.prefix);
    let keys = match is_prefix {
        true => rename::keys_with_prefix(ix, id),
        false => Default::default(),
    };
    // To where the prefix's escapes end, in the string at `span`.
    let prefix_part = move |span: Span| {
        let raw = a.text.get(span.start as usize..span.end as usize)?;
        let end = json::source_offset(raw, d.term.len())?;
        Some(Span::new(span.start, span.start + end as u32))
    };
    let uses = ix.uses.iter().filter_map(move |u| match u.kind {
        UseKind::Term { definition } | UseKind::Alias { definition } if definition == id => {
            Some(u.span)
        }
        UseKind::Compact { prefix_len, prefix } if prefix == id => {
            Some(Span::new(u.span.start, u.span.start + prefix_len))
        }
        UseKind::Term { definition } | UseKind::Alias { definition } if !keys.is_empty() => {
            let term = ix.definition(definition);
            let with_prefix = term.origin == Origin::Document && keys.contains(&term.key.start);
            with_prefix.then(|| prefix_part(u.span)).flatten()
        }
        _ => None,
    });
    let in_contexts = ix.context_strings.iter().filter_map(move |c| {
        if c.role.names_a_term() && c.term == Some(id) {
            return Some(c.span);
        }
        (is_prefix && c.prefix == Some(id))
            .then(|| prefix_part(c.span))
            .flatten()
    });
    uses.chain(in_contexts)
}

/// Where definition `d` of `a`'s index has its key: in `a`, or in a
/// workspace context file (its analysis, else its text on disk). `None` for
/// a bundled or remote context, or a file whose text no longer has the key
/// there.
pub(crate) fn definition_location(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    d: &Definition,
) -> Option<Location> {
    // As JSON reads the key: it may be written with escapes.
    let spells = |text: &str| {
        text.get(d.key.start as usize..d.key.end as usize)
            .is_some_and(|key| *json::value(key) == *d.term)
    };
    match &d.origin {
        Origin::Document => super::loc(a, enc, d.key),
        Origin::Remote(_) => None,
        Origin::File(url) => {
            let uri = file_key(url);
            if let Some(file) = k.get(&uri).filter(|f| spells(&f.text)) {
                return super::loc(file, enc, d.key);
            }
            let text = crate::workspace::read_text(&uri_to_path(&uri)?)?;
            if !spells(&text) {
                return None;
            }
            let lines = crate::analysis::LineIndex::new(&text);
            let pos = |o| crate::analysis::position_in(&lines, &text, enc, o);
            Some(Location {
                uri: super::uri(&uri)?,
                range: lsp_types::Range::new(pos(d.key.start), pos(d.key.end)),
            })
        }
    }
}

/// A workspace context file's URI and text, by its URL: its analysis's
/// text, else its text on disk.
pub(crate) fn context_file(k: &Knowledge, url: &str) -> Option<(String, Arc<str>)> {
    let uri = file_key(url);
    if let Some(f) = k.get(&uri) {
        let text = f.text.clone();
        return Some((uri, text));
    }
    let text = crate::workspace::read_text(&uri_to_path(&uri)?)?;
    Some((uri, Arc::from(text)))
}

/// A workspace context file as the document it is, by its URL: its
/// analysis, else its text on disk, read with the contexts the knowledge
/// and the disk have (and the bundled ones) and its URL as base.
fn context_analysis(k: &Knowledge, url: &str) -> Option<Arc<Analysis>> {
    /// Workspace context files by URL; the bundled contexts besides.
    struct Files<'k>(&'k Knowledge);
    impl ContextLoader for Files<'_> {
        fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
            if !url.starts_with("file:") {
                return Bundled.load(url);
            }
            let (_, text) = context_file(self.0, url).ok_or(LoadError::NotFound)?;
            Ok(RemoteDocument {
                url: url.to_string(),
                text,
            })
        }
    }
    let uri = file_key(url);
    if let Some(f) = k.get(&uri) {
        return Some(f.clone());
    }
    let text = crate::workspace::read_text(&uri_to_path(&uri)?)?;
    let (prefixes, syntax) = (Arc::default(), Syntax::JsonLd);
    let file = Analysis::with_loader(uri, &text, prefixes, false, syntax, &Files(k));
    Some(Arc::new(file))
}

#[cfg(test)]
thread_local! {
    /// The edits [`Changes::push`] compared on this thread: a clock cannot
    /// tell the work from a slow machine.
    static PUSH_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Collects text edits by document URI, each range once.
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) by_uri: HashMap<Uri, Vec<TextEdit>>,
}

impl Changes {
    /// Adds `edits` to those of `uri`. An edit one already there makes (the
    /// same range and text) is that edit; `Err` for another text at a range
    /// that has one: two readings of one place cannot both be written. The
    /// ranges there are looked up in a set, made once per call.
    pub(crate) fn push(
        &mut self,
        uri: &str,
        edits: impl IntoIterator<Item = (lsp_types::Range, String)>,
    ) -> Result<(), String> {
        let list = self.by_uri.entry(super::edited_uri(uri)?).or_default();
        let mut at: HashMap<lsp_types::Range, usize> =
            list.iter().enumerate().map(|(i, e)| (e.range, i)).collect();
        #[cfg(test)]
        PUSH_WORK.with(|w| w.set(w.get() + list.len()));
        for (range, new_text) in edits {
            #[cfg(test)]
            PUSH_WORK.with(|w| w.set(w.get() + 1));
            match at.get(&range) {
                Some(&i) if list[i].new_text == new_text => {}
                Some(&i) => {
                    return Err(format!(
                        "can't rename in {}: one place would get two texts, '{}' and '{new_text}'",
                        super::shown(uri),
                        list[i].new_text
                    ));
                }
                None => {
                    at.insert(range, list.len());
                    list.push(TextEdit { range, new_text });
                }
            }
        }
        Ok(())
    }

    /// `edits` (byte spans) of `text`, the text of `uri`. `Err` when one is
    /// not inside a JSON string: a term is written in one, and text written
    /// elsewhere lexes as other tokens (`http://e/` as a word and a comment).
    fn push_spans(
        &mut self,
        uri: &str,
        text: &str,
        enc: Encoding,
        edits: impl IntoIterator<Item = (Span, String)>,
    ) -> Result<(), String> {
        let edits: Vec<(Span, String)> = edits.into_iter().collect();
        if edits.is_empty() {
            return Ok(());
        }
        let toks = json::tokens(text);
        let in_string = |s: Span| {
            toks.get(toks.partition_point(|t| t.span.end <= s.start))
                .is_some_and(|t| {
                    let open = t.span.start as usize;
                    t.kind == TokenKind::String
                        && t.span.start < s.start
                        && s.end as usize <= json::string_end(text.as_bytes(), open).0
                })
        };
        if !edits.iter().all(|(s, _)| in_string(*s)) {
            return Err(format!(
                "can't rename in {}: a use there is not written in a JSON string",
                super::shown(uri)
            ));
        }
        let lines = crate::analysis::LineIndex::new(text);
        let pos = |o| crate::analysis::position_in(&lines, text, enc, o);
        let ranges = edits
            .into_iter()
            .map(|(span, t)| (lsp_types::Range::new(pos(span.start), pos(span.end)), t));
        self.push(uri, ranges)
    }
}

/// Whether a term definition written in `a` has the IRI `old`, or an
/// `@index` value no map uses gives it (a context file read as its own
/// document has no data, so no reference to them), or `a` uses a
/// definition of another text whose `@index` gives it.
pub(crate) fn names(a: &Analysis, old: &str) -> bool {
    let ix = &a.source_index;
    (ix.definitions.iter()).any(|d| d.origin == Origin::Document && d.iri.as_deref() == Some(old))
        || !rename::unused_index_values(&a.text, ix, old).is_empty()
        || !rename::index_definitions(ix, old).is_empty()
}

/// Adds the edits renaming IRI `old` to `new` in JSON-LD document `a` (and
/// in the workspace context files whose definitions it uses). `Err`, naming
/// the document, when a use there cannot be rewritten.
pub(crate) fn iri_rename(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    old: &str,
    new: &str,
    out: &mut Changes,
) -> Result<(), String> {
    let mut files: HashMap<String, (String, Arc<str>)> = HashMap::new();
    let mut text_of = |url: &str| {
        if !files.contains_key(url) {
            let f = context_file(k, url)?;
            files.insert(url.to_string(), f);
        }
        files.get(url).map(|(_, t)| t.clone())
    };
    let edits = rename::iri_edits(&a.text, &a.source_index, old, new, &mut text_of)
        .map_err(|e| format!("can't rename in {}: {e}", super::shown(&a.uri)))?;
    let (there, here): (Vec<_>, Vec<_>) = edits
        .into_iter()
        .partition(|e| matches!(e.origin, Origin::File(_)));
    out.push_spans(
        &a.uri,
        &a.text,
        enc,
        here.into_iter().map(|e| (e.span, e.text)),
    )?;
    for (url, (uri, text)) in &files {
        let edits = there
            .iter()
            .filter(|e| matches!(&e.origin, Origin::File(u) if **u == **url))
            .map(|e| (e.span, e.text.clone()));
        out.push_spans(uri, text, enc, edits)?;
    }
    Ok(())
}

/// `Err` when no new name renames term `t` of `a`: it is defined by a
/// bundled or remote context, or its key is its IRI.
pub(crate) fn check_term_renamable(a: &Analysis, t: TermAt) -> Result<(), String> {
    let d = a.source_index.definition(t.definition);
    match &d.origin {
        Origin::Remote(url) => Err(format!(
            "'{}' is defined by the context {url}, which is not in the workspace; it can't be renamed",
            d.term
        )),
        _ => rename::check_renamable(d),
    }
}

/// Renames the term (or keyword alias) `t` of `a` to `new_name`: its
/// definition's key and every use resolving to it, here and, for a term of
/// a workspace context file, in that file and every workspace document
/// using it. A term of a bundled or remote context is refused.
pub(crate) fn term_rename(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    t: TermAt,
    new_name: &str,
) -> Result<HashMap<Uri, Vec<TextEdit>>, String> {
    check_term_renamable(a, t)?;
    rename::check_term_name(new_name)?;
    let ix = &a.source_index;
    let d = ix.definition(t.definition);
    let mut out = Changes::default();
    if *d.term == *new_name {
        return Ok(out.by_uri);
    }
    let r = rename::TermRename {
        term: &d.term,
        new: new_name,
        prefix: rename::term_definition(ix, d).is_some_and(|td| td.prefix),
    };
    // Where the keys of the file start that are written with the renamed
    // prefix: the terms they define are renamed in the documents too.
    let mut file_keys = Default::default();
    // The text holding the definition; the documents using it besides.
    let (file_uri, mut docs): (String, Vec<&Analysis>) = match &d.origin {
        Origin::Remote(_) => unreachable!("refused by check_term_renamable"),
        Origin::Document => {
            let edits =
                rename::term_edits(&r, &a.text, ix, Some(t.definition), &|_| false, Some(d.key))?;
            out.push_spans(&a.uri, &a.text, enc, edits)?;
            // When the document is a context file, its users too.
            if r.prefix {
                file_keys = rename::keys_with_prefix(ix, t.definition);
            }
            // The document's own key: a view of a file is not the file.
            (normalize_uri(&a.uri), Vec::new())
        }
        // The file is renamed as the document it is, from its own index:
        // its contexts may name other contexts.
        Origin::File(url) => {
            let file = context_analysis(k, url)
                .ok_or_else(|| format!("can't read the context file {url}"))?;
            let file_uri = file_key(url);
            let shown = |e: String| format!("{e} (in {})", super::shown(&file_uri));
            let fix = &file.source_index;
            let own = |x: &&Definition| x.origin == Origin::Document && x.key == d.key;
            let id = (fix
                .definitions
                .iter()
                .position(|x| own(&x) && x.term == d.term))
            .map(|i| DefId(i as u32))
            .ok_or_else(|| {
                let e = format!("'{}' is not defined where it was", d.term);
                shown(format!("{e} (has the file changed?)"))
            })?;
            let edits = rename::term_edits(&r, &file.text, fix, Some(id), &|_| false, Some(d.key))
                .map_err(shown)?;
            out.push_spans(&file_uri, &file.text, enc, edits)?;
            if r.prefix {
                file_keys = rename::keys_with_prefix(fix, id);
            }
            (file_uri, vec![a])
        }
    };
    // Every workspace document that has the definition in one of its
    // contexts, through the file.
    for (_, src, other) in k.docs() {
        if src != Source::External
            && other.parsed.syntax == Syntax::JsonLd
            && other.uri != a.uri
            && normalize_uri(&other.uri) != file_uri
        {
            docs.push(other);
        }
    }
    let same = |source: &str, key: Span, term: &str| {
        source.starts_with("file:")
            && file_key(source) == file_uri
            && key == d.key
            && term == &*d.term
    };
    for doc in docs {
        let dix = &doc.source_index;
        let id = dix
            .definitions
            .iter()
            .position(|x| matches!(&x.origin, Origin::File(u) if same(u, x.key, &x.term)))
            .map(|i| DefId(i as u32));
        let in_scope = id.is_some()
            || dix.scopes().iter().any(|s| {
                dix.context(s).term(&d.term).is_some_and(|td| {
                    td.source
                        .as_deref()
                        .is_some_and(|u| same(u, td.span.unwrap_or_default(), &d.term))
                })
            });
        if !in_scope {
            continue;
        }
        let in_file = |x: &Definition| {
            matches!(&x.origin, Origin::File(u) if file_key(u) == file_uri)
                && file_keys.contains(&x.key.start)
        };
        let edits = rename::term_edits(&r, &doc.text, dix, id, &in_file, None)
            .map_err(|e| format!("{e} (in {})", super::shown(&doc.uri)))?;
        out.push_spans(&doc.uri, &doc.text, enc, edits)?;
    }
    Ok(out.by_uri)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::PrefixMap;
    use crate::workspace::{Workspace, path_to_uri};
    use std::path::PathBuf;

    /// A fresh directory (canonical), removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let d =
                std::env::temp_dir().join(format!("turtle-lsp-nav-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            TempDir(crate::workspace::real(&d))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// `text` (one line) with `edits` applied.
    fn apply(text: &str, edits: &[TextEdit]) -> String {
        let mut edits = edits.to_vec();
        edits.sort_by_key(|e| std::cmp::Reverse(e.range.start.character));
        let mut out = text.to_string();
        for e in edits {
            assert_eq!(e.range.start.line, 0);
            let (s, t) = (
                e.range.start.character as usize,
                e.range.end.character as usize,
            );
            out.replace_range(s..t, &e.new_text);
        }
        out
    }

    /// The use of a prefix written with an escape covers the escape: its
    /// highlight, and the term found on it, is `\u0065x`, not `\u`. The
    /// same compact IRI unescaped elsewhere keeps its own span.
    #[test]
    fn an_escaped_prefix_use_covers_the_escape() {
        let text = r#"{"@context": {"ex": "http://ex.org/"}, "@graph": [{"@id": "ex:a", "ex:p": 1}, {"@id": "ex:b", "\u0065x:p": 2}]}"#;
        let uri = "file:///w/a.jsonld";
        let a = Analysis::with_syntax(uri.into(), text, Arc::default(), true, Syntax::JsonLd);
        let at = |s: Span| &text[s.start as usize..s.end as usize];
        let escaped = text.find(r"\u0065x:p").unwrap() as u32;
        let t = term_at(&a, escaped + 4).expect("the prefix of \\u0065x:p");
        assert_eq!(at(t.span), r"\u0065x");
        assert!(term_at(&a, escaped + 8).is_none(), "the local name");
        let spans: Vec<&str> = use_spans(&a, t.definition).map(at).collect();
        assert_eq!(spans, ["ex", "ex", "ex", r"\u0065x"]);
    }

    /// A term of a workspace context file whose key is written with an
    /// escape (`"n\u0061me"`): definition and references from a use reach
    /// the key, over the whole escaped key, whether the file is read from
    /// the knowledge or from disk.
    #[test]
    fn an_escaped_context_key_is_found() {
        use crate::features::navigation::{definition, references};
        let dir = TempDir::new("escaped-key");
        let ctx = r#"{"@context":{"n\u0061me":"urn:p"}}"#;
        let user = r#"{"@context":"context.jsonld","@id":"urn:s","name":"Alice"}"#;
        std::fs::write(dir.0.join("context.jsonld"), ctx).unwrap();
        let mut ws = Workspace::new(vec![dir.0.clone()], PrefixMap::default());
        let uri = |name: &str| path_to_uri(&dir.0.join(name)).unwrap();
        ws.open_doc(uri("user.jsonld"), user.into(), 1);
        let enc = Encoding::Utf16;
        let cols = |l: &Location| (l.range.start.character, l.range.end.character);
        let key = (14, 23);
        assert_eq!(&ctx[14..23], r"n\u0061me");
        let name = user.find("name").unwrap() as u32;
        for in_knowledge in [false, true] {
            if in_knowledge {
                ws.open_doc(uri("context.jsonld"), ctx.into(), 1);
            }
            let a = ws.analysis(&uri("user.jsonld")).unwrap();
            assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
            let k = ws.knowledge();
            let has = k.get(&uri("context.jsonld")).is_some();
            assert_eq!(has, in_knowledge, "the file is in the knowledge");
            let pos = a.position(enc, name + 1);
            let defs = definition(&a, k, enc, pos, None);
            let found: Vec<(&str, (u32, u32))> =
                defs.iter().map(|l| (l.uri.as_str(), cols(l))).collect();
            assert_eq!(
                found,
                [(uri("context.jsonld").as_str(), key)],
                "definition, in the knowledge: {in_knowledge}"
            );
            let refs = references(&a, k, enc, pos, true);
            let mut found: Vec<(&str, (u32, u32))> =
                refs.iter().map(|l| (l.uri.as_str(), cols(l))).collect();
            found.sort();
            assert_eq!(
                found,
                [
                    (uri("context.jsonld").as_str(), key),
                    (uri("user.jsonld").as_str(), (name, name + 4)),
                ],
                "references, in the knowledge: {in_knowledge}"
            );
        }
    }

    /// References and highlights of a term list the places its contexts
    /// write it too: the prefix part of a compact IRI in a context string
    /// or a key, and a string that is the term as a whole (`@nest`,
    /// `@type`). Each set is the set a rename of the term edits.
    #[test]
    fn references_and_highlights_of_a_prefix_include_its_context_uses() {
        use crate::features::navigation::{highlights, references};
        /// A document, a term of it, and the ranges of every place the
        /// term is written, its key first.
        type Case = (&'static str, &'static str, &'static [(u32, u32)]);
        let cases: [Case; 7] = [
            // A use of a term whose key is written with the prefix.
            (
                r#"{"@context": {"ex": "http://example.org/", "ex:nick": {"@type": "@id"}}, "@id": "http://example.org/a", "ex:nick": "http://example.org/b"}"#,
                "ex",
                &[(15, 17), (44, 46), (105, 107)],
            ),
            // The audit's document: two context strings and one `@id`.
            (
                r#"{"@context": {"ex": "http://example.org/", "name": "ex:name", "knows": {"@id": "ex:knows", "@type": "@id"}}, "@id": "ex:a", "name": "A"}"#,
                "ex",
                &[(15, 17), (52, 54), (80, 82), (117, 119)],
            ),
            // A key written with the prefix, and no use outside the context.
            (
                r#"{"@context": {"ex": "http://example.org/", "ex:nick": {"@type": "@id"}}, "@id": "http://example.org/a"}"#,
                "ex",
                &[(15, 17), (44, 46)],
            ),
            // The prefix written with an escape: the escape is its text.
            (
                r#"{"@context": {"ex": "http://example.org/", "name": "\u0065x:name"}, "name": "A"}"#,
                "ex",
                &[(15, 17), (52, 59)],
            ),
            // A term that is no prefix: `ex:name` is an absolute IRI, and a
            // rename leaves it.
            (
                r#"{"@context": {"@version": 1.1, "ex": {"@id": "http://example.org/x"}, "name": "ex:name"}, "name": "A"}"#,
                "ex",
                &[(32, 34)],
            ),
            // A term named as a whole by `@nest`.
            (
                r#"{"@context": {"@version": 1.1, "ex": "http://example.org/", "box": "@nest", "name": {"@id": "ex:name", "@nest": "box"}}, "@id": "ex:a", "box": {"name": "A"}}"#,
                "box",
                &[(61, 64), (113, 116), (137, 140)],
            ),
            // A term named as a whole by `@type`.
            (
                r#"{"@context": {"ex": "http://example.org/", "D": "ex:D", "n": {"@id": "ex:n", "@type": "D"}}, "@id": "ex:a", "n": "1"}"#,
                "D",
                &[(44, 45), (87, 88)],
            ),
        ];
        let enc = Encoding::Utf16;
        let k = Knowledge::default();
        for (text, term, want) in cases {
            let uri = "file:///w/a.jsonld";
            let a = Analysis::with_syntax(uri.into(), text, Arc::default(), true, Syntax::JsonLd);
            assert!(a.parsed.errors.is_empty(), "{text}: {:?}", a.parsed.errors);
            for (s, e) in want {
                let written = json::value(&text[*s as usize..*e as usize]);
                assert_eq!(written, term, "{text}: the range {s}-{e}");
            }
            // The first range is the term's key.
            let at = want[0].0 + 1;
            let pos = a.position(enc, at);
            let sorted = |mut ranges: Vec<lsp_types::Range>| {
                ranges.sort_by_key(|r| r.start.character);
                let cols = ranges.iter().map(|r| {
                    assert_eq!((r.start.line, r.end.line), (0, 0));
                    (r.start.character, r.end.character)
                });
                cols.collect::<Vec<(u32, u32)>>()
            };
            let refs = references(&a, &k, enc, pos, true);
            assert_eq!(
                sorted(refs.iter().map(|l| l.range).collect()),
                want,
                "references in {text}"
            );
            let marks = highlights(&a, enc, pos);
            assert_eq!(
                sorted(marks.iter().map(|h| h.range).collect()),
                want,
                "highlights in {text}"
            );
            let t = term_at(&a, at).expect("the term's key");
            let changes = term_rename(&a, &k, enc, t, "zz").unwrap();
            let edits: Vec<lsp_types::Range> =
                changes.values().flatten().map(|e| e.range).collect();
            assert_eq!(sorted(edits), want, "rename edits in {text}");
        }
    }

    /// A term defined under an unquoted key is not renamed there:
    /// `http://e/` in its place would lex as a word and a comment.
    #[test]
    fn a_rename_through_an_unquoted_word_is_refused() {
        let dir = TempDir::new("bare-rename");
        let text = "{\"@context\": {\"@vocab\": \"http://ex.org/\", a: {}},\n  \"a\": 1, \"@type\": \"http://ex.org/a\"}";
        let mut ws = Workspace::new(vec![dir.0.clone()], PrefixMap::default());
        let uri = path_to_uri(&dir.0.join("a.jsonld")).unwrap();
        ws.open_doc(uri.clone(), text.into(), 1);
        let a = ws.analysis(&uri).unwrap();
        let at = text.rfind("http").unwrap() as u32 + 1;
        let pos = a.position(Encoding::Utf16, at);
        let scope = crate::features::navigation::PrefixScope {
            file: None,
            file_of: &mut |_| None,
        };
        let e = crate::features::navigation::rename(
            &a,
            ws.knowledge(),
            Encoding::Utf16,
            pos,
            "http://other.org/b",
            scope,
            crate::features::navigation::RdfXml::Edit,
        )
        .unwrap_err();
        assert!(e.contains("not written in a JSON string"), "{e}");
    }

    /// A prefix of a workspace context file, renamed from a document: every
    /// document using the file gets its uses renamed and what its own
    /// context writes with the prefix, whether or not it uses the prefix
    /// outside its context, so each expands as before.
    #[test]
    fn a_context_file_prefix_is_renamed_in_each_document_s_own_context_too() {
        let dir = TempDir::new("prefix-rename");
        let files = [
            (
                "ctx.jsonld",
                r#"{"@context": {"old": "http://ex.org/", "name": "old:name"}}"#,
            ),
            (
                "a.jsonld",
                r#"{"@context": "ctx.jsonld", "@id": "http://ex.org/a", "old:p": 1}"#,
            ),
            (
                "b.jsonld",
                r#"{"@context": ["ctx.jsonld", {"x": "old:x"}], "@id": "http://ex.org/b", "x": 1, "old:q": 2}"#,
            ),
            (
                "c.jsonld",
                r#"{"@context": ["ctx.jsonld", {"y": {"@id": "old:y"}}], "@id": "http://ex.org/c", "y": 1}"#,
            ),
        ];
        let mut ws = Workspace::new(vec![dir.0.clone()], PrefixMap::default());
        let uri = |name: &str| path_to_uri(&dir.0.join(name)).unwrap();
        for (name, text) in files {
            std::fs::write(dir.0.join(name), text).unwrap();
            ws.open_doc(uri(name), text.into(), 1);
        }
        let triples = |ws: &mut Workspace, name: &str| {
            let a = ws.analysis(&uri(name)).unwrap();
            assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
            let mut t: Vec<String> = a.parsed.triples.iter().map(|t| format!("{t:?}")).collect();
            t.sort();
            t
        };
        let before: Vec<Vec<String>> = files.iter().map(|f| triples(&mut ws, f.0)).collect();
        let a = ws.analysis(&uri("a.jsonld")).unwrap();
        let at = files[1].1.find("old:p").unwrap() as u32 + 1;
        let t = term_at(&a, at).expect("the prefix of old:p");
        let changes = term_rename(&a, ws.knowledge(), Encoding::Utf16, t, "neu").unwrap();
        let renamed: Vec<(&str, String)> = files
            .iter()
            .map(|(name, text)| {
                let edits = changes
                    .iter()
                    .find(|(u, _)| u.as_str() == uri(name))
                    .map_or(&[][..], |(_, e)| &e[..]);
                (*name, apply(text, edits))
            })
            .collect();
        assert_eq!(
            renamed[2].1,
            r#"{"@context": ["ctx.jsonld", {"x": "neu:x"}], "@id": "http://ex.org/b", "x": 1, "neu:q": 2}"#
        );
        assert_eq!(
            renamed[3].1,
            r#"{"@context": ["ctx.jsonld", {"y": {"@id": "neu:y"}}], "@id": "http://ex.org/c", "y": 1}"#
        );
        // Each expands as before.
        for (name, text) in &renamed {
            ws.open_doc(uri(name), text.clone(), 2);
        }
        ws.context_changed(&uri("ctx.jsonld"), false);
        for (i, (name, _)) in files.iter().enumerate() {
            assert_eq!(triples(&mut ws, name), before[i], "{name}");
        }
    }

    /// A view of a context file (a revision in a diff) is not the file: a
    /// term renamed in the view is renamed there alone. The documents that
    /// use the file keep the term the file still defines. (The session
    /// offers no rename in a view; this is the feature below it.)
    #[test]
    fn a_rename_in_a_view_of_a_context_file_edits_the_view_alone() {
        let dir = TempDir::new("view-rename");
        let ctx = r#"{"@context": {"name": "http://ex.org/name"}}"#;
        let user = r#"{"@context": "ctx.jsonld", "@id": "http://ex.org/a", "name": "A"}"#;
        let mut ws = Workspace::new(vec![dir.0.clone()], PrefixMap::default());
        let uri = |name: &str| path_to_uri(&dir.0.join(name)).unwrap();
        std::fs::write(dir.0.join("ctx.jsonld"), ctx).unwrap();
        std::fs::write(dir.0.join("a.jsonld"), user).unwrap();
        ws.index_paths(Workspace::scan_roots(std::slice::from_ref(&dir.0)));
        ws.open_doc(uri("a.jsonld"), user.into(), 1);
        let view = format!("{}?revision=1", uri("ctx.jsonld"));
        ws.open_doc(view.clone(), ctx.into(), 1);
        let a = ws.analysis(&view).unwrap();
        let t = term_at(&a, ctx.find("name").unwrap() as u32 + 1).expect("the term");
        let changes = term_rename(&a, ws.knowledge(), Encoding::Utf16, t, "label").unwrap();
        let edited: Vec<&str> = changes.keys().map(|u| u.as_str()).collect();
        assert_eq!(edited, [view.as_str()]);
        assert_eq!(
            apply(ctx, &changes.values().next().unwrap()[..]),
            r#"{"@context": {"label": "http://ex.org/name"}}"#
        );
    }
    /// One range gets one edit: the same edit twice is one, and two texts
    /// for one range are an error, not the first kept in silence.
    #[test]
    fn two_texts_for_one_range_are_an_error() {
        let uri = "file:///w/a.jsonld";
        let range = |from: u32, to: u32| {
            lsp_types::Range::new(
                lsp_types::Position::new(0, from),
                lsp_types::Position::new(0, to),
            )
        };
        let mut changes = Changes::default();
        let edit = |from, to, text: &str| [(range(from, to), text.to_string())];
        changes.push(uri, edit(1, 5, "label")).unwrap();
        changes.push(uri, edit(1, 5, "label")).unwrap();
        changes.push(uri, edit(8, 9, "x")).unwrap();
        let texts = |c: &Changes| -> Vec<String> {
            let edits = c.by_uri.values().flatten();
            edits.map(|e| e.new_text.clone()).collect()
        };
        assert_eq!(texts(&changes), ["label", "x"]);
        let refused = changes.push(uri, edit(1, 5, "title")).unwrap_err();
        // The file as the platform shows it: a URI with no drive on Windows.
        let file = crate::features::navigation::shown(uri);
        #[cfg(unix)]
        assert_eq!(file, "/w/a.jsonld");
        assert_eq!(
            refused,
            format!("can't rename in {file}: one place would get two texts, 'label' and 'title'")
        );
        assert_eq!(texts(&changes), ["label", "x"]);
    }

    /// A1/A2/A2-15 (and A1/S3/S3-08): renaming a term with N uses in one
    /// file does work in proportion to N: each edit's range is looked up in
    /// a set, not among all the edits before it. Counted ([`PUSH_WORK`]),
    /// not timed: double the uses, at most 2.05 times the work. One use per
    /// line. The scan before 08/07 counted 500,500, 2,001,000 and 8,002,000
    /// at 1,000, 2,000 and 4,000 uses; now 1,001, 2,001 and 4,001.
    #[test]
    fn a_rename_with_many_uses_in_one_file_does_work_in_proportion() {
        use crate::features::navigation::{PrefixScope, RdfXml, rename};
        let work = |n: usize| {
            let uses: String = (0..n)
                .map(|i| format!(",\n{{\"@id\": \"http://ex.org/{i}\", \"name\": \"n\"}}"))
                .collect();
            let text = format!(
                "{{\"@context\": {{\"name\": \"http://ex.org/name\"}}, \"@graph\": [{{}}{uses}]}}"
            );
            let a = Analysis::with_syntax(
                "file:///w/a.jsonld".into(),
                &text,
                Arc::default(),
                true,
                Syntax::JsonLd,
            );
            let pos = a.position(Encoding::Utf16, text.find("name").unwrap() as u32 + 1);
            let scope = PrefixScope {
                file: None,
                file_of: &mut |_| None,
            };
            let k = Knowledge::default();
            PUSH_WORK.with(|w| w.set(0));
            let edit = rename(&a, &k, Encoding::Utf16, pos, "label", scope, RdfXml::Edit).unwrap();
            let edits: usize = edit.changes.unwrap().values().map(Vec::len).sum();
            assert_eq!(edits, n + 1);
            PUSH_WORK.with(|w| w.get())
        };
        let counts: Vec<usize> = [1_000, 2_000, 4_000].map(work).to_vec();
        for pair in counts.windows(2) {
            assert!(
                pair[1] as f64 <= 2.05 * pair[0] as f64,
                "work for 1,000, 2,000 and 4,000 uses: {counts:?}"
            );
        }
    }
}
