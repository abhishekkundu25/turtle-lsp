//! SPARQL embedded in SHACL shapes: the query literals of a document
//! (`sh:select`, `sh:ask`, `sh:construct`, `sh:update`), the prefixes the
//! literal's node declares through `sh:prefixes`, and the map between a
//! literal's value and the document text (escapes included).
//!
//! The SHACL-SPARQL lint (`shacl_lint::sparql`) checks these queries. In
//! Turtle and TriG, the SPARQL display and completion features also run on
//! each query's value ([`SparqlAnalysis::embedded`]) and their positions are
//! mapped back: semantic tokens, completion and hover inside the literal. A
//! term's references and its rename reach the queries too ([`uses`],
//! [`term_rename`]).

use crate::analysis::{Analysis, EmbeddedQuery, Encoding, SparqlAnalysis};
use crate::features::prefixes::Scope;
use crate::features::semantic::Raw;
use crate::knowledge::Knowledge;
use crate::rdfxml::rename::Effect;
use crate::sparql::Form;
use crate::sparql::features as sparql;
use crate::syntax::strings::{self, Quote, StringMap};
use crate::syntax::{Iri, Node, PrefixMap, Span, Syntax, Triple, lexer};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::{Arc, OnceLock};

#[cfg(test)]
thread_local! {
    /// Queries this thread has parsed for the features, to tell a cached one.
    static PARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Passes this thread has made over a document's triples to find its
    /// query literals.
    static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Searches this thread has made for the query literal at an offset.
    static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Subject indexes this thread has built for a document's queries.
    static INDEXED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Triples read to build those indexes and to read a subject's triples
    /// through them.
    static TRIPLES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count(c: &'static std::thread::LocalKey<std::cell::Cell<usize>>) {
    c.with(|c| c.set(c.get() + 1));
}

/// This thread's (scans, lookups, subject indexes) so far.
#[cfg(test)]
pub(crate) fn counts() -> (usize, usize, usize) {
    (
        SCANS.with(|c| c.get()),
        LOOKUPS.with(|c| c.get()),
        INDEXED.with(|c| c.get()),
    )
}

struct V {
    select: Iri,
    ask: Iri,
    construct: Iri,
    update: Iri,
    prefixes: Iri,
    declare: Iri,
    imports: Iri,
    prefix: Iri,
    namespace: Iri,
}

fn v() -> &'static V {
    static V: OnceLock<V> = OnceLock::new();
    V.get_or_init(|| {
        let sh = |l: &str| Iri::intern(&format!("{}{l}", crate::shacl::SH));
        V {
            select: sh("select"),
            ask: sh("ask"),
            construct: sh("construct"),
            update: sh("update"),
            prefixes: sh("prefixes"),
            declare: sh("declare"),
            imports: Iri::intern("http://www.w3.org/2002/07/owl#imports"),
            prefix: sh("prefix"),
            namespace: sh("namespace"),
        }
    })
}

/// Whether `p` holds a SELECT or ASK query (the forms SHACL-SPARQL
/// constraints, validators and targets use; the lint checks only these).
pub(crate) fn is_select_or_ask(p: Iri) -> bool {
    p == v().select || p == v().ask
}

/// The document's triples by subject.
pub(crate) struct Index<'a> {
    triples: &'a [Triple],
    by_subject: FxHashMap<&'a Node, Vec<u32>>,
}

impl<'a> Index<'a> {
    pub(crate) fn new(triples: &'a [Triple]) -> Self {
        #[cfg(test)]
        count(&INDEXED);
        #[cfg(test)]
        TRIPLES_READ.with(|c| c.set(c.get() + triples.len()));
        let mut by_subject: FxHashMap<&Node, Vec<u32>> = FxHashMap::default();
        for (i, t) in triples.iter().enumerate() {
            by_subject.entry(&t.s).or_default().push(i as u32);
        }
        Index {
            triples,
            by_subject,
        }
    }

    pub(crate) fn objects(&self, s: &Node, p: Iri) -> impl Iterator<Item = &'a Node> + '_ {
        self.by_subject
            .get(s)
            .into_iter()
            .flatten()
            .map(|&i| &self.triples[i as usize])
            .inspect(|_| {
                #[cfg(test)]
                TRIPLES_READ.with(|c| c.set(c.get() + 1));
            })
            .filter(move |t| t.p == p)
            .map(|t| &t.o)
    }
}

fn literal(n: &Node) -> Option<&str> {
    match n {
        Node::Literal { value, .. } => Some(value),
        _ => None,
    }
}

/// `sh:declare` entries of `node` in the document `ix` indexes, and the
/// nodes it `owl:imports`.
fn declarations_in(
    ix: &Index,
    node: &Node,
    out: &mut Vec<(String, String)>,
    imports: &mut Vec<Node>,
) {
    let v = v();
    imports.extend(ix.objects(node, v.imports).cloned());
    for d in ix.objects(node, v.declare) {
        let part = |p: Iri| ix.objects(d, p).find_map(literal);
        if let (Some(prefix), Some(ns)) = (part(v.prefix), part(v.namespace)) {
            out.push((prefix.to_owned(), ns.to_owned()));
        }
    }
}

/// The by-subject indexes of other documents, by analysis, each built when
/// a query first asks for it.
type Others<'a> = FxHashMap<*const Analysis, Index<'a>>;

/// The prefixes a `sh:prefixes` value declares: its own `sh:declare`
/// entries and those of the ontologies it imports, from this document
/// (`ix`) and wherever the workspace describes them.
fn declarations<'a>(
    a: &'a Analysis,
    k: &'a Knowledge,
    ix: &Index<'a>,
    others: &mut Others<'a>,
    node: &Node,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen: FxHashSet<Node> = FxHashSet::default();
    let mut todo = vec![node.clone()];
    while let Some(n) = todo.pop() {
        if !seen.insert(n.clone()) {
            continue;
        }
        let mut imports = Vec::new();
        declarations_in(ix, &n, &mut out, &mut imports);
        if let Node::Iri(iri) = &n {
            for desc in k.descriptions(iri) {
                let other = desc.analysis;
                if !std::ptr::eq(other, a) {
                    let oix = others
                        .entry(std::ptr::from_ref(other))
                        .or_insert_with(|| Index::new(&other.parsed.triples));
                    declarations_in(oix, &n, &mut out, &mut imports);
                }
            }
        }
        // Blank nodes are local to their document: follow imported IRIs only.
        todo.extend(imports.into_iter().filter(|i| matches!(i, Node::Iri(_))));
    }
    out
}

/// The query literals of a document.
pub(crate) struct Queries<'a> {
    a: &'a Analysis,
    k: &'a Knowledge,
    /// The triples whose object is a query literal, by the literal's start.
    pub(crate) triples: &'a [u32],
    /// Built when prefixes are asked for.
    ix: std::cell::OnceCell<Index<'a>>,
    /// The other documents' indexes, built when a declaration is there.
    others: Others<'a>,
    declared: FxHashMap<&'a Node, Vec<(String, String)>>,
}

impl<'a> Queries<'a> {
    /// `None` when the document has no query literal (the common case; the
    /// literals are found once per analysis).
    pub(crate) fn new(a: &'a Analysis, k: &'a Knowledge) -> Option<Self> {
        let triples = query_literals(a);
        if triples.is_empty() {
            return None;
        }
        Some(Queries {
            a,
            k,
            triples,
            ix: std::cell::OnceCell::new(),
            others: FxHashMap::default(),
            declared: FxHashMap::default(),
        })
    }

    /// The document's triples by subject, built on first use.
    pub(crate) fn index(&self) -> &Index<'a> {
        self.ix.get_or_init(|| Index::new(&self.a.parsed.triples))
    }

    /// The literal of triple `i`.
    pub(crate) fn lit(&self, i: usize) -> Option<Lit<'a>> {
        lit_of(self.a, i)
    }

    /// The prefixes the queries of `s`, at offset `at`, are parsed with, in
    /// order (a later one wins): what its `sh:prefixes` values declare. When
    /// one of them is declared nowhere (projects that keep the declarations
    /// outside their Turtle files), the prefixes in scope at `at` come
    /// first, so that prefixed names are not all undeclared and a declared
    /// prefix still wins.
    pub(crate) fn prefixes(&mut self, s: &Node, at: u32) -> Vec<(String, String)> {
        let Queries {
            a,
            k,
            ix,
            others,
            declared,
            ..
        } = self;
        let ix = ix.get_or_init(|| Index::new(&a.parsed.triples));
        let mut out = Vec::new();
        let mut unresolved = false;
        for p in ix.objects(s, v().prefixes) {
            let decls = declared
                .entry(p)
                .or_insert_with(|| declarations(a, k, ix, others, p));
            unresolved |= decls.is_empty();
            out.extend(decls.iter().cloned());
        }
        if unresolved {
            let mut scope: Vec<(String, String)> = Scope::at(a, at)
                .iter()
                .map(|(n, ns)| (n.clone(), ns.clone()))
                .collect();
            scope.sort();
            scope.append(&mut out);
            out = scope;
        }
        out
    }

    /// The query of triple `i` as a SPARQL document, with the prefixes of
    /// its node.
    fn embed(&mut self, i: usize) -> Option<Embedded<'a>> {
        let lit = self.lit(i)?;
        let t = &self.a.parsed.triples[i];
        let prefixes = self.prefixes(&t.s, t.o_span.start);
        let key = i as u32;
        let cached = self.a.embedded_queries.lock().ok().and_then(|m| {
            m.get(&key)
                .filter(|e| e.prefixes == prefixes)
                .map(|e| e.query.clone())
        });
        let q = match cached {
            Some(q) => q,
            None => {
                #[cfg(test)]
                PARSED.with(|c| c.set(c.get() + 1));
                let map: PrefixMap = prefixes.iter().cloned().collect();
                let q = Arc::new(SparqlAnalysis::embedded(
                    self.a.uri.clone(),
                    lit.value,
                    Arc::new(map),
                ));
                if let Ok(mut m) = self.a.embedded_queries.lock() {
                    m.insert(
                        key,
                        EmbeddedQuery {
                            prefixes,
                            query: q.clone(),
                        },
                    );
                }
                q
            }
        };
        Some(Embedded {
            lit,
            q,
            open: false,
        })
    }
}

impl<'a> Queries<'a> {
    /// The query of triple `i`, whose literal is not yet closed, from its
    /// opening quotes to document offset `doc`, with `value` its value
    /// there. What follows the cursor in such a literal may be the rest of
    /// the document, not the query: it is never read. Parsed for each
    /// request.
    fn embed_to<'v>(&mut self, i: usize, doc: u32, value: &'v str) -> Embedded<'v>
    where
        'a: 'v,
    {
        let start = self.a.parsed.triples[i].o_span.start;
        let lit = Lit::new(&self.a.text, Span::new(start, doc), value);
        let s = &self.a.parsed.triples[i].s;
        let map: PrefixMap = self.prefixes(s, start).into_iter().collect();
        let q = Arc::new(SparqlAnalysis::embedded(
            self.a.uri.clone(),
            lit.value,
            Arc::new(map),
        ));
        Embedded { lit, q, open: true }
    }
}

/// The value of the string not yet closed that starts at document offset
/// `start`, up to `doc`: decoded as if it were closed there. `None` when
/// `doc` is inside an escape (`\u46` of `F`), as in a closed string:
/// cut there, the escape would read as another character.
fn open_value(text: &str, start: u32, doc: u32) -> Option<String> {
    let src = text.get(start as usize..doc as usize)?;
    let w = strings::Quote::of(src).width();
    let raw = src.as_bytes().get(w..)?;
    let mut i = 0;
    while i < raw.len() {
        i += match raw[i] {
            b'\\' => match raw.get(i + 1) {
                Some(b'u') => 6,
                Some(b'U') => 10,
                _ => 2,
            },
            _ => 1,
        };
    }
    if i > raw.len() {
        return None;
    }
    let mut closed = String::with_capacity(src.len() + w);
    closed.push_str(src);
    closed.push_str(src.get(..w)?);
    Some(strings::value(&closed))
}

/// The triples whose object is a query literal, sorted by the literal's
/// start (the parse can list a nested node's triples before its parent's).
fn query_literals(a: &Analysis) -> &[u32] {
    a.query_literals(|p| {
        #[cfg(test)]
        count(&SCANS);
        let v = v();
        let forms = [v.select, v.ask, v.construct, v.update];
        let mut out: Vec<u32> = p
            .triples
            .iter()
            .enumerate()
            .filter(|(_, t)| forms.contains(&t.p) && matches!(t.o, Node::Literal { .. }))
            .map(|(i, _)| i as u32)
            .collect();
        out.sort_by_key(|&i| p.triples[i as usize].o_span.start);
        out.shrink_to_fit();
        out
    })
}

fn lit_of(a: &Analysis, i: usize) -> Option<Lit<'_>> {
    let t = &a.parsed.triples[i];
    Some(Lit::new(&a.text, t.o_span, literal(&t.o)?))
}

/// A query literal: its span in the document, its delimiter and its value.
pub(crate) struct Lit<'a> {
    pub(crate) span: Span,
    /// Length of the opening quotes.
    pub(crate) quote: u32,
    delimiter: Quote,
    pub(crate) value: &'a str,
    /// `None` when the text is not a string encoding the value.
    map: Option<StringMap>,
}

impl<'a> Lit<'a> {
    pub(crate) fn new(text: &'a str, span: Span, value: &'a str) -> Self {
        let src = &text[span.start as usize..span.end as usize];
        let delimiter = Quote::of(src);
        let quote = delimiter.width() as u32;
        let map = src
            .get(quote as usize..)
            .and_then(|raw| StringMap::new(raw, value));
        Lit {
            span,
            quote,
            delimiter,
            value,
            map,
        }
    }

    /// The document offset of byte `off` of the value.
    pub(crate) fn offset(&self, off: usize) -> Option<u32> {
        let r = self.map.as_ref()?.raw(off)?;
        Some(self.span.start + self.quote + r as u32)
    }

    /// The value offset of document offset `doc`, when it is between the
    /// quotes and not inside an escape.
    pub(crate) fn value_offset(&self, doc: u32) -> Option<usize> {
        let r = doc.checked_sub(self.span.start + self.quote)?;
        self.map.as_ref()?.value(r as usize)
    }

    /// The span of value bytes `from..to`, or the whole literal.
    pub(crate) fn span(&self, from: usize, to: usize) -> Span {
        match (self.offset(from), self.offset(to)) {
            (Some(s), Some(e)) if s < e => Span::new(s, e),
            _ => self.span,
        }
    }

    /// Whether document offset `doc` is between the quotes.
    fn holds(&self, doc: u32) -> bool {
        doc >= self.span.start + self.quote
            && doc < self.span.end
            && self.offset(self.value.len()).is_some_and(|end| doc <= end)
    }
}

/// A query literal parsed as SPARQL.
struct Embedded<'a> {
    lit: Lit<'a>,
    q: Arc<SparqlAnalysis>,
    /// The literal is not yet closed: `lit` ends at the cursor.
    open: bool,
}

impl Embedded<'_> {
    /// The range in the document of a range of the query.
    fn range(&self, a: &Analysis, enc: Encoding, r: Range) -> Option<Range> {
        let at = |p: Position| {
            let off = self.q.offset(enc, p)? as usize;
            Some(a.position(enc, self.lit.offset(off)?))
        };
        Some(Range::new(at(r.start)?, at(r.end)?))
    }

    /// Whether the literal is one string token with no fault, so that the
    /// edits [`Self::edit`] maps into it leave one. An open one is closed
    /// here after a space: a quote before the cursor is no part of the end.
    fn sound(&self, a: &Analysis) -> bool {
        let token = &a.text[self.lit.span.start as usize..self.lit.span.end as usize];
        let closed;
        let text = if self.open {
            closed = format!("{token} {}", &token[..self.lit.quote as usize]);
            &closed
        } else {
            token
        };
        lexer::tokenize(text)
            .first()
            .is_some_and(|t| t.kind == lexer::Kind::String && t.error().is_none())
    }

    /// The document edit that makes edit `t` of the query: its range mapped,
    /// its text escaped for the literal's delimiter. A [`Self::sound`]
    /// literal stays one string, and its value is the query with `t` made:
    /// the range cuts no escape, and an escaped text neither starts nor ends
    /// with a raw quote. An empty text could join the quotes on its two
    /// sides, and three end a long string: `None` there.
    fn edit(&self, a: &Analysis, enc: Encoding, t: &TextEdit) -> Option<TextEdit> {
        let at = |p| self.lit.offset(self.q.offset(enc, p)? as usize);
        let span = Span::new(at(t.range.start)?, at(t.range.end)?);
        let text = a.text.as_bytes();
        let quote = text.get(self.lit.span.start as usize);
        let sides = [span.start as usize - 1, span.end as usize];
        if t.new_text.is_empty() && sides.iter().all(|&i| text.get(i) == quote) {
            return None;
        }
        Some(TextEdit {
            range: a.range(enc, span),
            new_text: strings::escape(&t.new_text, self.lit.delimiter),
        })
    }

    /// Completion item `item` of the query with its edits mapped into the
    /// document. `None` when one cannot be, when two overlap, or when one
    /// deletes: none does, and of two deletions side by side [`Self::edit`]
    /// would not see the quotes they join.
    fn item(
        &self,
        a: &Analysis,
        enc: Encoding,
        mut item: CompletionItem,
    ) -> Option<CompletionItem> {
        // Every item has an edit: a bare label would go in unescaped.
        let Some(CompletionTextEdit::Edit(main)) = &mut item.text_edit else {
            return None;
        };
        let edit = |t: &TextEdit| match t.new_text.as_str() {
            "" => None,
            _ => self.edit(a, enc, t),
        };
        *main = edit(main)?;
        for t in item.additional_text_edits.iter_mut().flatten() {
            *t = edit(t)?;
            if t.range.start < main.range.end && main.range.start < t.range.end {
                return None;
            }
        }
        Some(item)
    }
}

/// Whether the document can embed queries the editor features map: Turtle
/// and TriG (JSON-LD strings escape differently, an RDF/XML literal is
/// XML text, as is an OWL/XML one, and an OWL Functional string escapes
/// only `\"` and `\\`; none of the last three is edited).
fn embeds(a: &Analysis) -> bool {
    match a.parsed.syntax {
        Syntax::Turtle | Syntax::TriG => true,
        Syntax::NTriples
        | Syntax::NQuads
        | Syntax::JsonLd
        | Syntax::RdfXml
        | Syntax::OwlFunctional
        | Syntax::OwlXml => false,
    }
}

/// The query whose literal holds document offset `offset` between its quotes.
fn at<'a>(a: &'a Analysis, k: &'a Knowledge, offset: u32) -> Option<Embedded<'a>> {
    let (i, _) = holding(a, offset)?;
    Queries::new(a, k)?.embed(i)
}

/// The triple whose query literal holds document offset `offset`: the
/// string token at `offset` first (most offsets are in none), then the query
/// literal that starts last before it.
fn holding(a: &Analysis, offset: u32) -> Option<(usize, bool)> {
    if !embeds(a) {
        return None;
    }
    let tokens = a.tokens();
    let i = tokens.partition_point(|t| t.start < offset);
    let t = tokens.get(i.checked_sub(1)?)?;
    if t.kind != lexer::Kind::String || offset > t.end || (offset == t.end && !t.is_open_string()) {
        return None;
    }
    #[cfg(test)]
    count(&LOOKUPS);
    let triples = &a.parsed.triples;
    let queries = query_literals(a);
    let j = queries.partition_point(|&q| triples[q as usize].o_span.start <= offset);
    let q = *queries.get(j.checked_sub(1)?)? as usize;
    if t.is_open_string() {
        // Not read past the cursor: the rest of the token may be the rest of
        // the document.
        let w = strings::Quote::of(t.text(&a.text)).width() as u32;
        let ok = triples[q].o_span.start == t.start && offset >= t.start + w;
        return ok.then_some((q, true));
    }
    lit_of(a, q).filter(|l| l.holds(offset)).map(|_| (q, false))
}

/// Whether document offset `offset` is inside a query literal.
pub(crate) fn in_query(a: &Analysis, offset: u32) -> bool {
    holding(a, offset).is_some()
}

/// Adds the SPARQL tokens of the queries overlapping `from..to`, as spans of
/// the document text (unsorted).
pub(crate) fn semantic_tokens(a: &Analysis, k: &Knowledge, from: u32, to: u32, out: &mut Vec<Raw>) {
    if !embeds(a) {
        return;
    }
    let Some(mut qs) = Queries::new(a, k) else {
        return;
    };
    // The literals are in text order and do not overlap.
    let triples = &a.parsed.triples;
    let span = |i: u32| triples[i as usize].o_span;
    let first = qs.triples.partition_point(|&i| span(i).end <= from);
    let last = qs.triples.partition_point(|&i| span(i).start <= to);
    for n in first..last.max(first) {
        let i = qs.triples[n] as usize;
        let Some(e) = qs.embed(i) else {
            continue;
        };
        for r in sparql::semantic_tokens_raw(&e.q, k) {
            let (Some(start), Some(end)) =
                (e.lit.offset(r.start as usize), e.lit.offset(r.end as usize))
            else {
                continue;
            };
            if end > from && start <= to && start < end {
                out.push(Raw { start, end, ..r });
            }
        }
    }
}

/// Completion at document offset `offset`, when it is inside a query
/// literal: the SPARQL completion of the query, its edits mapped into the
/// document.
pub(crate) fn completion(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    offset: u32,
) -> Option<CompletionResponse> {
    let (i, open) = holding(a, offset)?;
    let mut qs = Queries::new(a, k)?;
    let none = CompletionResponse::Array(vec![]);
    let value;
    let e = if open {
        let start = a.parsed.triples[i].o_span.start;
        let Some(v) = open_value(&a.text, start, offset) else {
            return Some(none);
        };
        value = v;
        qs.embed_to(i, offset, &value)
    } else {
        qs.embed(i)?
    };
    let Some(pos) = e
        .lit
        .value_offset(offset)
        .map(|v| e.q.position(enc, v as u32))
    else {
        return Some(none);
    };
    let mut items = match sparql::completion_at(&e.q, k, enc, pos) {
        Some(CompletionResponse::List(l)) => l,
        Some(CompletionResponse::Array(items)) => CompletionList {
            is_incomplete: false,
            items,
        },
        None => return Some(none),
    };
    // One proof for the literal: each item's edits then keep it.
    if !items.items.is_empty() && !e.sound(a) {
        items.items.clear();
    }
    let mapped = items.items.into_iter();
    items.items = mapped.filter_map(|item| e.item(a, enc, item)).collect();
    Some(CompletionResponse::List(items))
}

/// Hover at document offset `offset`, when it is inside a query literal:
/// the SPARQL hover of the query, its range mapped into the document.
pub(crate) fn hover(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    offset: u32,
) -> Option<Option<Hover>> {
    let e = at(a, k, offset)?;
    let Some(v) = e.lit.value_offset(offset) else {
        return Some(None);
    };
    let mut h = sparql::hover(&e.q, k, enc, e.q.position(enc, v as u32));
    if let Some(h) = &mut h {
        h.range = h.range.and_then(|r| e.range(a, enc, r));
    }
    Some(h)
}

/// Whether `a` is a Turtle or TriG document with query literals (found
/// once per analysis).
pub(crate) fn has_queries(a: &Analysis) -> bool {
    embeds(a) && !query_literals(a).is_empty()
}

/// The spans in `a` of the uses of IRI `iri` in its query literals (Turtle
/// and TriG), `a` left out, in text order.
pub(crate) fn uses(a: &Analysis, k: &Knowledge, iri: &str) -> Vec<Span> {
    let mut out = Vec::new();
    if !embeds(a) {
        return out;
    }
    let Some(mut qs) = Queries::new(a, k) else {
        return out;
    };
    for n in 0..qs.triples.len() {
        let Some(e) = qs.embed(qs.triples[n] as usize) else {
            continue;
        };
        let refs = e.q.doc.structure().refs.iter();
        let named = refs.filter(|r| r.form != Form::A && r.iri.as_deref() == Some(iri));
        out.extend(named.map(|r| e.lit.span(r.span.start as usize, r.span.end as usize)));
    }
    out
}

/// Adds to `changes` the edits that rename IRI `old` to `new_iri` in the
/// query literals of `a` (Turtle and TriG): each query's own rename
/// ([`sparql::rdf_term_rename`]), mapped into its literal and escaped for
/// the literal's delimiter. `Err` when a query cannot take its edits, or
/// its literal would not read as the renamed query.
pub(crate) fn term_rename(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    old: &str,
    new_iri: &str,
    changes: &mut std::collections::HashMap<Uri, Vec<TextEdit>>,
) -> Result<(), String> {
    if !embeds(a) {
        return Ok(());
    }
    let Some(mut qs) = Queries::new(a, k) else {
        return Ok(());
    };
    for n in 0..qs.triples.len() {
        let Some(e) = qs.embed(qs.triples[n] as usize) else {
            continue;
        };
        let mut edit = WorkspaceEdit::default();
        sparql::rdf_term_rename(old, new_iri, std::slice::from_ref(&e.q), enc, &mut edit)?;
        let edits = edit
            .changes
            .into_iter()
            .flatten()
            .flat_map(|(_, edits)| edits);
        let edits: Vec<TextEdit> = edits.collect();
        if edits.is_empty() {
            continue;
        }
        let edits: Option<Vec<TextEdit>> = edits.iter().map(|t| e.edit(a, enc, t)).collect();
        // They come in text order. Each is inside a token of its own, so no
        // two touch: what [`Embedded::edit`] says of one holds for all.
        let apart = |w: &[TextEdit]| w[0].range.end < w[1].range.start;
        let edits = edits.filter(|edits| edits.windows(2).all(apart) && e.sound(a));
        let Some(edits) = edits else {
            return Err(format!(
                "can't rename in {}: line {}: the query here would not read as the renamed query",
                super::navigation::shown(&a.uri),
                crate::rdfxml::rename::line(&a.text, e.lit.span.start)
            ));
        };
        let uri = super::navigation::edited_uri(&a.uri)?;
        changes.entry(uri).or_default().extend(edits);
    }
    Ok(())
}

/// Whether `now`, the value after a rename of the query literal of triple
/// `i` of `a`, reads as the query did with each IRI as `effect` leaves it
/// ([`sparql::kept_query`]); the query is the one [`term_rename`] parsed.
pub(crate) fn query_kept(a: &Analysis, i: usize, now: &str, effect: Effect) -> bool {
    let parsed = a.embedded_queries.lock().ok();
    let q = parsed.and_then(|m| m.get(&(i as u32)).map(|e| e.query.clone()));
    q.is_some_and(|q| sparql::kept_query(&q, now, &q.external, effect).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::Source;

    const HEAD: &str = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n";

    fn shapes(queries: usize) -> String {
        let mut text = HEAD.to_string();
        for i in 0..queries {
            text.push_str(&format!(
                "ex:S{i} sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE {{ $this ex:p{i} ?o }}\" ] .\n"
            ));
        }
        text
    }

    fn analysis(text: &str) -> Arc<Analysis> {
        Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ))
    }

    fn parsed() -> usize {
        PARSED.with(|c| c.get())
    }

    /// A rename does not edit a query whose string is not yet closed: the
    /// rest of the document would be read as the query.
    #[test]
    fn a_rename_refuses_a_query_not_yet_closed() {
        let text = format!(
            "{HEAD}ex:S sh:prefixes ex:P ;\n    sh:select \"\"\"SELECT $this WHERE {{ $this ex:foo ?o }}\nex:T ex:foo ex:U .\n"
        );
        let a = analysis(&text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let mut changes = std::collections::HashMap::new();
        let r = term_rename(
            &a,
            &k,
            Encoding::Utf8,
            "http://example.com/foo",
            "http://example.com/bar",
            &mut changes,
        );
        assert!(r.is_err() && changes.is_empty(), "{r:?} {changes:?}");
    }

    /// `text` with `edits` (byte ranges, in order) made.
    fn edited(text: &str, edits: &[(usize, usize, String)]) -> String {
        let (mut out, mut at) = (String::new(), 0);
        for (from, to, new) in edits {
            out.push_str(&text[at..*from]);
            out.push_str(new);
            at = *to;
        }
        out + &text[at..]
    }

    /// A completion item that makes `main` and `extra` in a query.
    fn item(main: TextEdit, extra: Option<TextEdit>) -> CompletionItem {
        CompletionItem {
            text_edit: Some(CompletionTextEdit::Edit(main)),
            additional_text_edits: extra.map(|t| vec![t]),
            ..Default::default()
        }
    }

    /// An edit of a query mapped into its literal, compared with a full
    /// lexing of the edited document: the literal is one string token, its
    /// value is the query with the edit made, and no other token changes. An
    /// open literal stays open, and reads so up to the cursor. For each
    /// delimiter (`~` is its quote), at each place of the query. A literal
    /// with a fault takes no edit.
    #[test]
    fn an_accepted_edit_of_a_query_leaves_one_string_with_its_value() {
        let closed = [
            ("", true),
            ("ab", true),
            ("a\\~b\\~", true),
            ("é\\n\\u00e9\\\\c", true),
            ("a\\qb", false),
            ("a\\uD800b", false),
        ];
        let closed_long = [
            "a~~b", "~a~b", "~~\\~~~b", "a\\~~~b", "a~\\\\~b", "a\nb", "~\r\n~b",
        ];
        let open = [
            ("", true),
            ("ab", true),
            ("a\\~", true),
            ("é\\\\\\n", true),
            ("a\\qb", false),
        ];
        let open_long = ["~", "~~", "a~", "a~~", "~~b~", "a\\~~~", "a\nb~", "~\r\n~~"];
        let texts = [
            "", "x", " ", "~", "~~~", "x~", "'\"", "\\", "\\~", "~\\", "\n", "~\r\n~", "\t\u{1}",
            "é\\u",
        ];
        let line = "PREFIX x: <http://example.org/~>\n";
        let (mut made, mut deleted) = (0, 0);
        for delimiter in ["\"", "'", "\"\"\"", "'''"] {
            let long = delimiter.len() == 3;
            // (the text to the cursor or the closing quotes, whether it has
            // no fault, whether it is closed, what follows)
            let mut rows: Vec<(&str, bool, bool, &str)> = Vec::new();
            rows.extend(closed.map(|(b, ok)| (b, ok, true, " ; ex:p ex:o .\n")));
            for rest in [" ex:p ex:o .\n", "\nb~ ; ex:p ex:o .\n"] {
                rows.extend(open.map(|(b, ok)| (b, ok, false, rest)));
                rows.extend(
                    open_long
                        .iter()
                        .filter(|_| long)
                        .map(|b| (*b, true, false, rest)),
                );
            }
            rows.extend(
                closed_long
                    .iter()
                    .filter(|_| long)
                    .map(|b| (*b, true, true, " .\n")),
            );
            for (body, ok, is_closed, rest) in rows {
                let quoted = |s: &str| s.replace('~', &delimiter[..1]);
                let head = format!("{HEAD}ex:S sh:select ");
                let start = head.len();
                let end = if is_closed { delimiter } else { "" };
                let before = format!("{head}{delimiter}{}{end}", quoted(body));
                let cursor = before.len();
                let text = before + &quoted(rest);
                let a = analysis(&text);
                let k = Knowledge::default();
                let i = query_literals(&a)[0] as usize;
                let mut qs = Queries::new(&a, &k).unwrap();
                let value;
                let e = if is_closed {
                    qs.embed(i).unwrap()
                } else {
                    value = open_value(&text, start as u32, cursor as u32).unwrap();
                    qs.embed_to(i, cursor as u32, &value)
                };
                let query = e.lit.value;
                let old = lexer::tokenize(&text);
                let token = old.iter().position(|t| t.start as usize == start).unwrap();
                for enc in [Encoding::Utf8, Encoding::Utf16] {
                    let at = |v: usize| e.q.position(enc, v as u32);
                    let places: Vec<usize> = (0..=query.len())
                        .filter(|&v| query.is_char_boundary(v))
                        // Not between `\r` and `\n`: it has no position.
                        .filter(|&v| e.q.offset(enc, at(v)) == Some(v as u32))
                        .collect();
                    // The document with the edits, checked; false when refused.
                    let make = |main: (usize, usize, String), extra: Option<(usize, String)>| {
                        let main_edit =
                            TextEdit::new(Range::new(at(main.0), at(main.1)), main.2.clone());
                        let extra_edit = (extra.as_ref())
                            .map(|(v, t)| TextEdit::new(Range::new(at(*v), at(*v)), t.clone()));
                        let got = match e.sound(&a) {
                            false => None,
                            // A rename deletes, a completion item does not.
                            true if main.2.is_empty() => {
                                e.edit(&a, enc, &main_edit).map(|t| item(t, None))
                            }
                            true => e.item(&a, enc, item(main_edit, extra_edit)),
                        };
                        let Some(got) = got else {
                            return false;
                        };
                        let Some(CompletionTextEdit::Edit(got_main)) = got.text_edit else {
                            panic!("{got:?}");
                        };
                        let mut cuts: Vec<_> = extra.into_iter().map(|(v, t)| (v, v, t)).collect();
                        cuts.push(main);
                        cuts.sort_by_key(|c| (c.0, c.1));
                        let want = edited(query, &cuts);
                        let offset = |p| a.offset(enc, p).unwrap() as usize;
                        let mut edits: Vec<_> = got
                            .additional_text_edits
                            .into_iter()
                            .flatten()
                            .chain([got_main])
                            .map(|t| (offset(t.range.start), offset(t.range.end), t.new_text))
                            .collect();
                        edits.sort_by_key(|c| (c.0, c.1));
                        let now = edited(&text, &edits);
                        let why = format!("{text:?} with {edits:?}: {now:?}");
                        let new = lexer::tokenize(&now);
                        assert_eq!(new.len(), old.len(), "{why}");
                        for (n, (o, w)) in old.iter().zip(&new).enumerate() {
                            assert_eq!(o.kind, w.kind, "{why}");
                            if n != token {
                                let read = (o.error(), o.text(&text));
                                assert_eq!(read, (w.error(), w.text(&now)), "{why}");
                            }
                        }
                        let t = &new[token];
                        assert_eq!(t.start as usize, start, "{why}");
                        if is_closed {
                            assert!(t.error().is_none(), "{why}");
                            assert_eq!(strings::value(t.text(&now)), want, "{why}");
                        } else {
                            assert!(t.is_open_string(), "{why}");
                            let cursor = cursor + now.len() - text.len();
                            let got = open_value(&now, start as u32, cursor as u32);
                            assert_eq!(got.as_deref(), Some(&*want), "{why}");
                        }
                        true
                    };
                    for (n, &from) in places.iter().enumerate() {
                        for &to in &places[n..] {
                            // The word typed in an open literal ends at the cursor.
                            if !is_closed && to < query.len() {
                                continue;
                            }
                            for new in texts.map(quoted) {
                                if new.is_empty() {
                                    // Refused when it could join raw quotes.
                                    deleted += usize::from(make((from, to, new), None));
                                    continue;
                                }
                                let why = format!("{new:?} at {from}..{to} of {text:?}");
                                assert_eq!(make((from, to, new), None), ok, "{why}");
                                made += usize::from(ok);
                            }
                            for &v in &places {
                                let taken = make((from, to, "x".into()), Some((v, quoted(line))));
                                let inside = from < v && v < to;
                                assert_eq!(
                                    taken,
                                    ok && !inside,
                                    "a line at {v} in {from}..{to} of {text:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(made > 10_000 && deleted > 500, "{made} {deleted}");
    }

    /// Two edits of one item that overlap are refused: a client may drop
    /// them, or make them in either order. Two that only touch are not.
    #[test]
    fn an_item_with_overlapping_edits_is_refused() {
        let a = analysis(&shapes(1));
        let k = Knowledge::default();
        let e = Queries::new(&a, &k)
            .unwrap()
            .embed(query_literals(&a)[0] as usize)
            .unwrap();
        let edit = |from, to| {
            TextEdit::new(
                Range::new(Position::new(0, from), Position::new(0, to)),
                "x".into(),
            )
        };
        let taken = |main, extra| {
            e.item(&a, Encoding::Utf8, item(main, Some(extra)))
                .is_some()
        };
        for ((from, to), ok) in [
            ((0, 2), true),
            ((2, 4), true),
            ((4, 4), true),
            ((6, 6), true),
            ((6, 8), true),
            ((3, 5), false),
            ((4, 6), false),
            ((5, 5), false),
            ((5, 7), false),
            ((3, 8), false),
        ] {
            assert_eq!(taken(edit(4, 6), edit(from, to)), ok, "{from}..{to}");
        }
    }

    /// An edit to empty text that would join raw quotes of a long string is
    /// refused: three of them end it. A completion item never deletes.
    #[test]
    fn a_deletion_that_would_join_raw_quotes_is_refused() {
        for (query, from, to, ok) in [
            ("a~x~~b", 2, 3, false),
            ("a~~x~b", 3, 4, false),
            // Next to the closing quotes.
            ("a~x", 2, 3, false),
            ("a~xy~~b", 2, 3, true),
            ("a~~xb", 3, 4, true),
        ] {
            for q in ["\"", "'"] {
                let text = format!("{HEAD}ex:S sh:select ~~~{query}~~~ .\n").replace('~', q);
                let a = analysis(&text);
                let k = Knowledge::default();
                let e = Queries::new(&a, &k)
                    .unwrap()
                    .embed(query_literals(&a)[0] as usize)
                    .unwrap();
                let range = Range::new(Position::new(0, from), Position::new(0, to));
                let deletion = TextEdit::new(range, String::new());
                let got = e.edit(&a, Encoding::Utf8, &deletion);
                assert_eq!(got.is_some(), ok, "{text}");
                assert_eq!(e.item(&a, Encoding::Utf8, item(deletion, None)), None);
            }
        }
    }

    /// A rename to a shorter name deletes characters. It is made, but in a
    /// long string where it would join raw quotes: there it is refused.
    #[test]
    fn a_rename_to_a_shorter_name_reaches_the_query() {
        let rename = |query: &str, old: &str, new: &str| {
            let text = format!("{HEAD}ex:S sh:prefixes ex:P ; sh:select {query} .\n");
            let a = analysis(&text);
            let mut k = Knowledge::default();
            k.set("file:///w/shapes.ttl", Source::Open, a.clone());
            let mut changes = std::collections::HashMap::new();
            term_rename(&a, &k, Encoding::Utf8, old, new, &mut changes)?;
            let offset = |p| a.offset(Encoding::Utf8, p).unwrap() as usize;
            let edits: Vec<_> = (changes.into_values().flatten())
                .map(|t| (offset(t.range.start), offset(t.range.end), t.new_text))
                .collect();
            let now = edited(&text, &edits);
            Ok::<_, String>(now[now.find("sh:select ").unwrap() + 10..now.len() - 3].to_owned())
        };
        let ns = "http://example.com/";
        for q in ["\"", "'", "\"\"\"", "'''"] {
            let query = |name: &str| {
                format!("{q}SELECT * WHERE {{ ?s ex:{name} ?o ; <{ns}{name}> ?p }}{q}")
            };
            assert_eq!(
                rename(
                    &query("prices"),
                    &format!("{ns}prices"),
                    &format!("{ns}price")
                ),
                Ok(query("price"))
            );
        }
        // An IRI may hold `'`.
        let ask = "'''ASK { ?s <http://example.com/'x''> ?o }'''";
        let r = rename(ask, "http://example.com/'x''", "http://example.com/'''");
        assert!(r.is_err(), "{r:?}");
    }

    /// Completion lexed the whole literal for each item, up to 200 times for
    /// one keystroke in a long query. It is lexed once.
    #[test]
    fn completion_lexes_the_query_literal_once() {
        let terms: String = (0..100).map(|i| format!("ex:q{i} a ex:C .\n")).collect();
        let body = "?s ex:p ?o . ".repeat(1_000);
        let text = format!(
            "{HEAD}{terms}ex:S sh:prefixes ex:P ; sh:select \"SELECT * WHERE {{ {body}?s ex:q ?o }}\" .\n"
        );
        let a = analysis(&text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let at = (text.find("?s ex:q ?o").unwrap() + "?s ex:q".len()) as u32;
        a.tokens();
        lexer::LEXED.with(|c| c.set(0));
        let got = completion(&a, &k, Encoding::Utf16, at);
        let lexed = lexer::LEXED.with(|c| c.get());
        let Some(CompletionResponse::List(l)) = got else {
            panic!("{got:?}");
        };
        assert!(l.items.len() >= 100, "{}", l.items.len());
        assert!(lexed < 2 * body.len(), "{lexed} bytes lexed");
    }

    /// The read-back check takes a changed query literal only when the
    /// query reads as the renamed one: the rename's own value passes; a
    /// value that renames another term, or none, is refused; so is a
    /// literal that is no query the rename parsed.
    #[test]
    fn a_query_literal_is_kept_only_as_the_renamed_query() {
        let text = shapes(1);
        let a = analysis(&text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let (old, new) = ("http://example.com/p0", "http://example.com/q0");
        let effect = Effect::Maps(Iri::intern(old), Iri::intern(new));
        let mut changes = std::collections::HashMap::new();
        term_rename(&a, &k, Encoding::Utf8, old, new, &mut changes).unwrap();
        let i = query_literals(&a)[0] as usize;
        let value = "SELECT $this WHERE { $this ex:p0 ?o }";
        let kept = |now: &str| query_kept(&a, i, now, effect);
        assert!(kept(&value.replace("ex:p0", "ex:q0")));
        assert!(kept(&value.replace("ex:p0", "<http://example.com/q0>")));
        assert!(!kept(value), "the old name left");
        assert!(!kept(&value.replace("ex:p0", "ex:r0")), "another name");
        assert!(!kept(&value.replace("?o", "?x")), "another variable");
        // A literal of another triple, which no rename parsed.
        assert!(!query_kept(
            &a,
            i + 1,
            &value.replace("ex:p0", "ex:q0"),
            effect
        ));
    }

    /// Each feature call parsed every query it touched again (500 queries:
    /// a keystroke went from 1.1 to 2.9 ms). A query is parsed once per
    /// document, and again only when its prefixes change.
    #[test]
    fn a_query_literal_is_parsed_once_per_document() {
        let text = shapes(40);
        let a = analysis(&text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let before = parsed();
        let mut first = Vec::new();
        semantic_tokens(&a, &k, 0, text.len() as u32, &mut first);
        assert_eq!(parsed() - before, 40);
        assert!(!first.is_empty());
        let mut again = Vec::new();
        semantic_tokens(&a, &k, 0, text.len() as u32, &mut again);
        assert_eq!(parsed() - before, 40, "the second call parsed nothing");
        assert_eq!(first.len(), again.len());
        // Completion and hover at a query take the cached parse too, with
        // the same answer as the first time.
        let at = (text.find("$this ex:p7").unwrap() + "$this ex:p".len()) as u32;
        let a_items = completion(&a, &k, Encoding::Utf16, at).is_some();
        hover(&a, &k, Encoding::Utf16, at);
        assert!(a_items);
        assert_eq!(parsed() - before, 40);
        // Other documents have their own.
        let b = analysis(&text);
        let mut other = Vec::new();
        semantic_tokens(&b, &k, 0, text.len() as u32, &mut other);
        assert_eq!(parsed() - before, 80);
    }

    /// Mapping a token of a long query to the document is not a walk from
    /// the literal's start (A2-5): with and without escapes.
    #[test]
    fn timing_semantic_tokens_of_a_long_query() {
        for (line, sep) in [("?s ex:p ?o . ", ""), ("?s ex:p ?o .", "\\n")] {
            let body = format!("{line}{sep}").repeat(4000);
            let text = format!(
                "{HEAD}ex:S sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT * WHERE {{ {body}}}\" ] .\n"
            );
            let a = analysis(&text);
            let mut k = Knowledge::default();
            k.set("file:///w/shapes.ttl", Source::Open, a.clone());
            let mut out = Vec::new();
            // The query parse, cached for the timed run.
            semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
            assert!(out.len() > 12_000, "{}", out.len());
            let t = std::time::Instant::now();
            out.clear();
            semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
            let took = t.elapsed();
            assert!(out.len() > 12_000, "{}", out.len());
            assert!(took.as_millis() < 100, "{sep:?}: {took:?}");
        }
    }

    /// B2/T4/b2-T4-6: the declarations of N queries, each with a
    /// `sh:prefixes` node of its own, are read through the index, not by a
    /// scan of every triple per node: double N, at most 2.05 times the
    /// triples read (the base took 3.9 times the time, 0.4 s for one call
    /// at 2,000). Also with the declarations in another document.
    #[test]
    fn semantic_tokens_of_queries_with_their_own_prefix_nodes_read_linearly() {
        let head = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n";
        // The triples one call reads for `n` queries.
        let read = |n: usize, elsewhere: bool| {
            let (mut queries, mut decls) = (head.to_string(), head.to_string());
            for i in 0..n {
                queries.push_str(&format!(
                    "<urn:s{i}> sh:prefixes <urn:p{i}> ; sh:ask \"ASK {{}}\" .\n"
                ));
                let d = format!(
                    "<urn:p{i}> sh:declare [ sh:prefix \"x\" ; sh:namespace \"http://example.org/\" ] .\n"
                );
                if elsewhere { &mut decls } else { &mut queries }.push_str(&d);
            }
            let a = analysis(&queries);
            let mut k = Knowledge::default();
            k.set("file:///w/shapes.ttl", Source::Open, a.clone());
            if elsewhere {
                let d = Arc::new(Analysis::new(
                    "file:///w/decls.ttl".into(),
                    &decls,
                    Arc::new(PrefixMap::default()),
                    true,
                ));
                k.set("file:///w/decls.ttl", Source::Disk, d);
            }
            TRIPLES_READ.with(|c| c.set(0));
            let mut out = Vec::new();
            semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
            assert!(out.len() >= n, "{}", out.len());
            TRIPLES_READ.with(|c| c.get())
        };
        for elsewhere in [false, true] {
            let (small, big) = (read(1_000, elsewhere), read(2_000, elsewhere));
            assert!(small >= 1_000, "{small}");
            assert!(
                big as f64 <= 2.05 * small as f64,
                "elsewhere {elsewhere}: 1,000 queries {small}, 2,000 {big}"
            );
        }
    }

    /// A completion or hover in Turtle looked for a query literal in every
    /// triple first, two passes per request, and a query hit built a subject
    /// index of the whole document (A2-12). Now the token at the cursor says
    /// whether it is in a string at all; the query literals are found in one
    /// pass per analysis and searched; the index is built for prefixes only.
    #[test]
    fn a_request_outside_a_query_makes_no_pass_over_the_triples() {
        let text = format!(
            "{}ex:x <http://www.w3.org/2000/01/rdf-schema#label> \"plain text\" .\n",
            shapes(40)
        );
        let a = analysis(&text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let (s0, l0, i0) = counts();
        let since = || {
            let (s, l, i) = counts();
            (s - s0, l - l0, i - i0)
        };
        let ask = |offset: u32| {
            (
                completion(&a, &k, Encoding::Utf16, offset).is_some(),
                hover(&a, &k, Encoding::Utf16, offset).is_some(),
            )
        };
        // On a name: not in a string, so not in a query.
        let name = text.rfind("ex:x").unwrap() as u32 + 3;
        assert_eq!(ask(name), (false, false));
        assert_eq!(since(), (0, 0, 0), "on a name");
        // In a label: one pass finds the query literals, once per analysis,
        // and each request searches them once.
        let label = text.find("plain").unwrap() as u32 + 2;
        assert_eq!(ask(label), (false, false));
        assert_eq!(since(), (1, 2, 0), "in a label, the first time");
        assert_eq!(ask(label), (false, false));
        assert_eq!(since(), (1, 4, 0), "in a label, again: no pass");
        // In a query: one search each, and the index for its prefixes.
        let query = (text.find("$this ex:p7").unwrap() + "$this ex:p".len()) as u32;
        assert_eq!(ask(query), (true, true));
        // Each request still builds the subject index: the cached parse is
        // keyed by the query's prefixes, which its `sh:prefixes` give.
        assert_eq!(since(), (1, 6, 2), "in a query");
    }

    /// The search finds the literal a walk over every query literal finds,
    /// at every offset: around tags and datatypes, long quotes, escapes,
    /// nested nodes and an unterminated query.
    #[test]
    fn holding_finds_what_a_walk_over_every_query_finds() {
        let body = format!(
            "{HEAD}ex:x <http://www.w3.org/2000/01/rdf-schema#label> \"a \\\"label\\\"\"@en .\n\
             ex:S sh:sparql [ sh:select \"\"\"SELECT $this\nWHERE {{ $this ex:p \"x\" }}\"\"\" ;\n\
               sh:message [ sh:ask 'ASK {{ ?s ex:p \\'a\\u00e9\\' }}' ] ] .\n\
             ex:T sh:select \"SELECT * {{ }}\"@en, \"ASK {{}}\"^^ex:q ; sh:update \"\" .\n"
        );
        for text in [
            body.clone(),
            format!("{body}ex:U sh:select \"SELECT ?unended"),
        ] {
            let a = analysis(&text);
            let mut held = 0;
            for offset in 0..=text.len() as u32 {
                let walk = query_literals(&a)
                    .iter()
                    .map(|&i| i as usize)
                    .find(|&i| lit_of(&a, i).is_some_and(|l| l.holds(offset)));
                let got = holding(&a, offset).map(|(i, _)| i);
                if offset == text.len() as u32 && text.ends_with("?unended") {
                    // The end of a string not yet closed is in it too.
                    assert!(got.is_some(), "{offset} in {text:?}");
                } else {
                    assert_eq!(got, walk, "{offset} in {text:?}");
                }
                held += usize::from(walk.is_some());
            }
            assert!(held > 60, "{held}");
        }
    }

    /// What the workspace declares for a query's `sh:prefixes` node can change
    /// without the document changing; then the query is parsed again.
    /// The class of A1/A1/A1-08: the namespace `e:` has in a query, for
    /// each set of `sh:prefixes` sources: declared ones win; with one
    /// declared nowhere, the prefixes in scope at the query come first; a
    /// `@prefix` after the query does not count.
    #[test]
    fn query_prefixes_follow_the_declarations_then_the_scope_at_the_query() {
        let head = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix e: <urn:file:> .\n\
                    <urn:P> sh:declare [ sh:prefix \"e\" ; sh:namespace \"urn:declared:\" ] .\n";
        let after = "@prefix e: <urn:last:> .\n";
        // (sh:prefixes sources, what follows the query, the namespace)
        let cases = [
            ("<urn:P>", "", Some("urn:declared:")),
            ("<urn:P>, <urn:missing>", "", Some("urn:declared:")),
            ("<urn:P>, <urn:missing>", after, Some("urn:declared:")),
            ("<urn:missing>", "", Some("urn:file:")),
            ("<urn:missing>", after, Some("urn:file:")),
        ];
        for (sources, tail, expected) in cases {
            let text = format!(
                "{head}<urn:S> sh:prefixes {sources} ; sh:select \"SELECT ?s WHERE {{ ?s e:p ?o }}\" .\n{tail}"
            );
            let a = analysis(&text);
            let mut k = Knowledge::default();
            k.set("file:///w/shapes.ttl", Source::Open, a.clone());
            let at = text.find("e:p").unwrap() as u32 + 1;
            let shown = hover(&a, &k, Encoding::Utf16, at)
                .flatten()
                .map(|h| format!("{:?}", h.contents))
                .unwrap_or_default();
            for ns in ["urn:declared:", "urn:file:", "urn:last:"] {
                assert_eq!(
                    shown.contains(&format!("<{ns}>")),
                    expected == Some(ns),
                    "{sources} {tail:?}: {shown}"
                );
            }
        }
    }

    #[test]
    fn a_query_is_parsed_again_when_its_prefixes_change() {
        let shape = |ns: &str| {
            format!(
                "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\nex:S sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE {{ $this my:p ?o }}\" ] .\n{ns}"
            )
        };
        let a = analysis(&shape(""));
        let declarations = Arc::new(Analysis::new(
            "file:///w/decls.ttl".into(),
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\nex:P sh:declare [ sh:prefix \"my\" ; sh:namespace \"http://my.org/\" ] .\n",
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let before = parsed();
        let mut out = Vec::new();
        semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
        semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
        assert_eq!(parsed() - before, 1);
        k.set("file:///w/decls.ttl", Source::Disk, declarations);
        semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
        assert_eq!(parsed() - before, 2, "parsed again with the new prefix");
        semantic_tokens(&a, &k, 0, u32::MAX, &mut out);
        assert_eq!(parsed() - before, 2);
    }
}
