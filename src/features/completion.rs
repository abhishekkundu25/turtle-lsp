//! Context-aware completion.
//!
//! - `prefix:` + partial local name: terms of that namespace, from the bundled
//!   vocabulary and from everything the workspace uses. A well-known prefix that
//!   is not declared yet gets its `@prefix` line added on accept.
//! - Anything else: prefixes (declared, project, well-known), keywords, and
//!   resources described in the workspace.
//! - In the query literal of a SHACL shape: SPARQL completion
//!   ([`super::embedded`]).
//! - In any other string, and in an IRI: nothing.
//! - In OWL Functional syntax: the keywords and the terms of the kinds the
//!   grammar takes at the cursor (`ofn`).
//! - In OWL/XML: the element names the schema takes at the cursor and the
//!   terms of the element's kind in an IRI value (`owx`).
//! - In RDF/XML: the node or property element names that fit at the cursor,
//!   and the IRIs of `rdf:about`, `rdf:resource` and `rdf:datatype`
//!   (`rdfxml`).
//!
//! Candidates are ranked by position: after `a` classes come first, in predicate
//! position properties come first. Before that, [`ranking`] puts what the
//! ontology and the SHACL shapes expect at the cursor on top (and offers it even
//! when nothing is typed yet). Results are capped; `isIncomplete` makes the
//! client ask again as the user types.
//!
//! The candidate sources, the ranking and the item building are shared with
//! SPARQL completion (`sparql::features::completion`), which finds the slot
//! and the subject from the query's structure instead.

mod jsonld;
mod ofn;
mod owx;
pub(crate) mod ranking;
mod rdfxml;

// `ranking` and the other modules of this directory write IRIs through here.
pub(crate) use crate::syntax::names::shorten;

use super::prefixes::{Scope, declaration_edit};
use crate::analysis::{Analysis, Encoding};
use crate::knowledge::Knowledge;
use crate::syntax::lexer::{Kind, Token};
use crate::syntax::names::{Shortener, is_pn_chars, is_pn_local};
use crate::syntax::{Iri, PrefixMap, RDF_TYPE, Span, Syntax};
use crate::vocab::{TermKind, VOCABS, split_namespace};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::json;

pub(crate) const LIMIT: usize = 200;

#[cfg(test)]
thread_local! {
    /// Labels this thread has built for workspace terms: a cut list builds
    /// those it keeps, a full one all that match.
    static LABELLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tokens this thread's statement walks ([`place_at`]) have read.
    static WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a label built for a workspace term (see [`LABELLED`]).
fn labelled() {
    #[cfg(test)]
    LABELLED.with(|c| c.set(c.get() + 1));
}

/// The labels this thread has built for workspace terms so far.
#[cfg(test)]
pub(crate) fn labels_built() -> usize {
    LABELLED.with(|c| c.get())
}
/// Vocabularies searched by local name even when their prefix is not declared.
const COMMON: &[&str] = &[
    "rdf", "rdfs", "owl", "xsd", "skos", "sh", "dcterms", "foaf", "schema", "prov",
];

/// What kind of term belongs at the cursor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Slot {
    Subject,
    Predicate,
    Object,
    Class,
    Datatype,
}

pub(crate) struct Candidate {
    /// Ranking tier (see [`ranking`]); sorts before everything else.
    pub(crate) tier: u8,
    pub(crate) label: String,
    pub(crate) kind: CompletionItemKind,
    pub(crate) detail: String,
    pub(crate) iri: Option<String>,
    pub(crate) rank: u8,
    /// A prefix to declare on accept: (name, namespace).
    pub(crate) import: Option<(String, String)>,
}

impl Candidate {
    /// A candidate that is no term (a keyword, a variable, a function).
    pub(crate) fn plain(
        label: String,
        kind: CompletionItemKind,
        detail: String,
        rank: u8,
    ) -> Candidate {
        Candidate {
            tier: ranking::NONE,
            label,
            kind,
            detail,
            iri: None,
            rank,
            import: None,
        }
    }
}

/// How the document's syntax declares a prefix, as named in item details:
/// `@prefix` (Turtle, TriG) or `PREFIX` (SPARQL).
pub(crate) type Directive = &'static str;

pub fn complete(a: &Analysis, k: &Knowledge, enc: Encoding, pos: Position) -> CompletionResponse {
    complete_in(a, k, enc, pos, false)
}

/// [`complete`], for a client that takes snippets (`snippetSupport`) when
/// `snippets` is set: an OWL Functional keyword is then written with its
/// operands as placeholders, and an OWL/XML element whole or with its end
/// tag.
pub(crate) fn complete_in(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    snippets: bool,
) -> CompletionResponse {
    complete_with(a, k, enc, pos, snippets, &PrefixMap::default())
}

/// [`complete_in`], with `project` the project's prefixes where `a` is
/// (`prefixes.ttl`, the setting): an OWL Functional document, which takes
/// none as its own, is offered them as the well-known ones, each adding
/// its declaration on accept.
pub(crate) fn complete_with(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    snippets: bool,
    project: &PrefixMap,
) -> CompletionResponse {
    if !super::completes(a.parsed.syntax) {
        return CompletionResponse::Array(vec![]);
    }
    let Some(offset) = a.offset(enc, pos) else {
        return CompletionResponse::Array(vec![]);
    };
    let offset = offset as usize;
    // JSON-LD and the read-only syntaxes each have their module; the Turtle
    // family goes on below, on the tokens.
    match a.parsed.syntax {
        Syntax::JsonLd => return jsonld::complete(a, k, enc, offset),
        Syntax::OwlFunctional => return ofn::complete(a, k, enc, offset, snippets, project),
        Syntax::OwlXml => return owx::complete(a, k, enc, offset, snippets),
        Syntax::RdfXml => return rdfxml::complete(a, k, enc, offset, snippets),
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads => {}
    }
    if let Some(r) = super::embedded::completion(a, k, enc, offset as u32) {
        return r;
    }
    // In any other string (a label, a description) nothing: editors suggest
    // while typing in Turtle strings, for the queries. Nor in a comment, nor
    // in an IRI, closed or not: a name written there would be read as an
    // IRI of its own. A comment, a string not closed and an open IRI hold
    // the cursor at their end too.
    let t = a.tokens();
    let i = t.partition_point(|t| t.start < offset as u32);
    let at = i.checked_sub(1).map(|i| t[i]);
    if let Some(t) = at {
        let open_iri = t.kind == Kind::Error && a.text.as_bytes()[t.start as usize] == b'<';
        let open = open_iri || t.kind == Kind::Comment || unterminated(&t);
        let inside = offset < t.end as usize || (open && offset == t.end as usize);
        if inside && (matches!(t.kind, Kind::String | Kind::Iri | Kind::Comment) || open_iri) {
            return CompletionResponse::Array(vec![]);
        }
    }
    let text: &str = &a.text;
    // A name or word token the cursor is in or at the end of is what is
    // typed: from its start, replaced to its end. Else the scan finds what
    // is typed (`@pre`, read as a language tag), and the token it agrees
    // with, or with nothing typed a name that starts at the cursor, is
    // replaced to its end.
    let is_name = |t: &Token| match t.kind {
        Kind::PName
        | Kind::A
        | Kind::Boolean
        | Kind::BNode
        | Kind::Graph
        | Kind::SparqlPrefix
        | Kind::SparqlBase
        | Kind::SparqlVersion => true,
        // A word that is no keyword, or a blank node's `_:` with no label.
        Kind::Error => {
            let t = t.text(text);
            t.starts_with(char::is_alphabetic) || t == "_:"
        }
        _ => false,
    };
    let (start, end) = match at.filter(|t| is_name(t) && offset <= t.end as usize) {
        Some(t) => (t.start as usize, t.end as usize),
        None => {
            let start = word_start(text, offset);
            let next = t
                .get(i)
                .copied()
                .filter(|t| start == offset && t.start as usize == offset && is_name(t));
            let end = at
                .filter(|t| t.start as usize == start && offset < t.end as usize)
                .or(next)
                .map_or(offset, |t| t.end as usize);
            (start, end)
        }
    };
    let typed = &text[start..offset];
    let replace = a.range(enc, Span::new(start as u32, end as u32));
    // Only what is declared above the cursor can be written there.
    let prefixes = Scope::at(a, start as u32);
    if let Some(d) = directive_at(text, t, start as u32, end as u32) {
        return declaration(d, typed, k, &prefixes, replace);
    }
    let Some(place) = place_at(a, start as u32) else {
        return CompletionResponse::Array(vec![]);
    };
    let slot = place.slot;

    let ranked = match slot {
        Slot::Predicate => ranking::predicates(a, k, start as u32, &prefixes),
        Slot::Object => ranking::objects(a, k, start as u32, &prefixes, &|iri| {
            may_match(&iri, typed, &prefixes)
        }),
        _ => ranking::Ranking::default(),
    };

    let mut cands: Vec<Candidate> = Vec::new();
    let mut incomplete = false;
    // The ranking moves some terms up; the long lists are cut around those.
    let promoted = |iri: Iri| ranked.iris.contains_key(&iri);
    let best = Best {
        typed,
        promoted: &promoted,
    };

    if let Some(colon) = typed.find(':') {
        match prefixed_terms(
            k,
            &typed[..colon],
            &typed[colon + 1..],
            slot,
            &prefixes,
            Some(best),
            &any,
        ) {
            Some(c) => cands = c,
            None => return CompletionResponse::Array(vec![]),
        }
    } else {
        incomplete = true;
        prefix_candidates(&mut cands, typed, &prefixes, "@prefix", false);
        let keywords: &[(&str, &str)] = match slot {
            Slot::Subject if place.directive => &[
                ("@prefix", "@prefix ex: <http://example.org/> ."),
                ("@base", "@base <> ."),
                ("PREFIX", "PREFIX"),
                ("BASE", "BASE"),
            ],
            Slot::Predicate => &[("a", "rdf:type")],
            Slot::Subject | Slot::Datatype => &[],
            Slot::Object | Slot::Class => &[("true", "xsd:boolean"), ("false", "xsd:boolean")],
        };
        for (k, d) in keywords {
            if typed.is_empty() || k.starts_with(typed) {
                cands.push(Candidate::plain(
                    k.to_string(),
                    CompletionItemKind::KEYWORD,
                    d.to_string(),
                    1,
                ));
            }
        }
        described_candidates(&mut cands, typed, slot, k, &prefixes, Some(best));
        if !typed.starts_with('@') {
            local_name_candidates(&mut cands, typed, slot, &prefixes, &any);
        }
    }

    let at = typed_term(a, k, offset as u32);
    incomplete |= finish(&mut cands, ranked, slot, typed, k, &prefixes, at);
    let mut items = items(cands, replace, &prefixes, "@prefix", |p, ns| {
        declaration_edit(a, enc, p, ns, start as u32)
    });
    // A literal offered at the start of one replaces it whole; one that
    // spans lines cannot be replaced.
    if let Some(end) = t
        .get(i)
        .filter(|s| start == offset && s.start as usize == offset)
        .and_then(|s| literal_end(t, i, s))
    {
        let whole = a.range(enc, Span::new(start as u32, end));
        let one_line = !text[start..end as usize].contains(['\n', '\r']);
        items.retain_mut(|item| {
            let literal = item.kind == Some(CompletionItemKind::VALUE) && item.data.is_none();
            if let (true, Some(CompletionTextEdit::Edit(e))) = (literal, &mut item.text_edit) {
                e.range = whole;
                return one_line;
            }
            true
        });
    }
    spaced(&mut items, replace, text, end);
    CompletionResponse::List(CompletionList {
        is_incomplete: incomplete,
        items,
    })
}

/// Whether `t` is a string with no closing quote.
fn unterminated(t: &Token) -> bool {
    t.kind == Kind::String && t.is_open_string()
}

/// The end of the literal whose string `s`, the `i`th of the tokens `t`,
/// starts at the cursor: after its language tag or its `^^` datatype.
fn literal_end(t: &[Token], i: usize, s: &Token) -> Option<u32> {
    if s.kind != Kind::String || unterminated(s) {
        return None;
    }
    Some(match (t.get(i + 1), t.get(i + 2)) {
        (Some(tag), _) if tag.kind == Kind::LangTag => tag.end,
        (Some(c), Some(dt))
            if c.kind == Kind::Caret2 && matches!(dt.kind, Kind::Iri | Kind::PName) =>
        {
            dt.end
        }
        _ => s.end,
    })
}

/// Where the cursor is in a directive: on the name a prefix declaration
/// declares, after it (the prefix's name), or elsewhere.
#[derive(Clone, Copy)]
enum InDirective<'a> {
    Name,
    Namespace(&'a str),
    Elsewhere,
}

/// Whether the word that starts at `start` is in a directive, from its
/// keyword to its `.` (to its last operand for the SPARQL forms), and where:
/// read from the three tokens before it at most (keyword, name, IRI). The
/// namespace goes after the name, where none follows the word, which ends
/// at `end`.
fn directive_at<'a>(text: &'a str, t: &[Token], start: u32, end: u32) -> Option<InDirective<'a>> {
    let before = &t[..t.partition_point(|t| t.end <= start)];
    let mut operands = before.iter().rev().filter(|t| t.kind != Kind::Comment);
    // The name, or the name and the IRI, between the keyword and the word.
    let mut between: Option<&Token> = None;
    let mut n = 0;
    let keyword = loop {
        let tok = operands.next()?;
        match tok.kind {
            kind if is_directive(kind) => break tok,
            Kind::PName | Kind::Iri | Kind::String | Kind::Error if n < 2 => {
                between = Some(tok);
                n += 1;
            }
            _ => return None,
        }
    };
    let sparql = matches!(
        keyword.kind,
        Kind::SparqlPrefix | Kind::SparqlBase | Kind::SparqlVersion
    );
    let prefix = matches!(keyword.kind, Kind::PrefixDirective | Kind::SparqlPrefix);
    if sparql && n >= if prefix { 2 } else { 1 } {
        return None;
    }
    Some(match between {
        None if prefix => InDirective::Name,
        Some(name) if prefix && n == 1 && name.kind == Kind::PName => {
            let next = t[t.partition_point(|t| t.start < end)..]
                .iter()
                .find(|t| t.kind != Kind::Comment);
            // An IRI, closed or not (not `<<`, a triple term's).
            let iri = next.is_some_and(|t| {
                t.kind == Kind::Iri || (t.kind == Kind::Error && t.text(text).starts_with('<'))
            });
            match name.text(text).strip_suffix(':') {
                Some(p) if !iri => InDirective::Namespace(p),
                _ => InDirective::Elsewhere,
            }
        }
        _ => InDirective::Elsewhere,
    })
}

/// The completion in a directive: prefix names on a prefix declaration's
/// name, the well-known namespace of that name after it, nothing else.
/// None adds a declaration.
fn declaration(
    d: InDirective,
    typed: &str,
    k: &Knowledge,
    prefixes: &PrefixMap,
    replace: Range,
) -> CompletionResponse {
    let mut cands = Vec::new();
    match d {
        InDirective::Name => prefix_names(&mut cands, typed, prefixes),
        InDirective::Namespace(p) => {
            if let Some(v) = VOCABS.by_prefix(p) {
                cands.push(Candidate::plain(
                    format!("<{}>", v.namespace),
                    CompletionItemKind::MODULE,
                    format!("{p}:"),
                    0,
                ));
            }
        }
        InDirective::Elsewhere => return CompletionResponse::Array(vec![]),
    }
    let incomplete = finish(
        &mut cands,
        ranking::Ranking::default(),
        Slot::Subject,
        typed,
        k,
        prefixes,
        None,
    );
    let items = items(cands, replace, prefixes, "@prefix", |_, _| None::<TextEdit>);
    CompletionResponse::List(CompletionList {
        is_incomplete: incomplete || matches!(d, InDirective::Name),
        items,
    })
}

fn term_item_kind(kind: TermKind) -> CompletionItemKind {
    match kind {
        TermKind::Class => CompletionItemKind::CLASS,
        TermKind::Property => CompletionItemKind::PROPERTY,
        TermKind::Individual => CompletionItemKind::ENUM_MEMBER,
    }
}

/// What a completion keeps of a long list of candidates: the best
/// [`LIMIT`] + 1 (one more than it shows, to tell it cut some), by the order
/// [`finish`] sorts in, and every candidate `promoted` says the ranking will
/// move up, which that order does not know. `typed` is what was typed, as
/// [`finish`] gets it.
#[derive(Clone, Copy)]
pub(crate) struct Best<'a> {
    pub(crate) typed: &'a str,
    pub(crate) promoted: &'a dyn Fn(Iri) -> bool,
}

/// Whether a term may be offered: its IRI, and what the list knows of it
/// ([`Known`]). A filter runs before a long list is cut ([`Best`]), so that
/// the terms it keeps fill the list. Each list calls it once per term, after
/// its own checks, so a filter may record what it accepts (JSON-LD keeps the
/// first spelling of each IRI so).
pub(crate) type Fits<'a> = &'a dyn Fn(&str, Known) -> bool;

/// What a list knows of a term it asks [`Fits`] about: its kind in the
/// bundled vocabulary, or the handle of a term the workspace defines or
/// uses (so that a filter need not look its IRI up again).
#[derive(Clone, Copy)]
pub(crate) enum Known {
    Vocab(TermKind),
    Workspace(Iri),
}

impl Known {
    /// The kind in the bundled vocabulary; `None` for a workspace term.
    pub(crate) fn vocab(self) -> Option<TermKind> {
        match self {
            Known::Vocab(kind) => Some(kind),
            Known::Workspace(_) => None,
        }
    }
}

/// Every term fits.
pub(crate) fn any(_: &str, _: Known) -> bool {
    true
}

/// The terms of the namespace `pfx` stands for whose local name matches
/// `local` and that `fits` keeps, as [`namespace_terms`] lists them. `None`
/// when `pfx` is neither declared nor a well-known prefix (a well-known one
/// is added on accept).
pub(crate) fn prefixed_terms(
    k: &Knowledge,
    pfx: &str,
    local: &str,
    slot: Slot,
    prefixes: &PrefixMap,
    best: Option<Best>,
    fits: Fits,
) -> Option<Vec<Candidate>> {
    let (ns, import) = match prefixes.get(pfx) {
        Some(ns) => (ns.clone(), None),
        None => {
            let v = VOCABS.by_prefix(pfx)?;
            (
                v.namespace.to_string(),
                Some((pfx.to_string(), v.namespace.to_string())),
            )
        }
    };
    Some(namespace_terms(
        k,
        &ns,
        local,
        slot,
        &|l| format!("{pfx}:{l}"),
        import,
        best,
        fits,
    ))
}

/// The terms of namespace `ns` whose local name matches `local` and that
/// `fits` keeps, labelled `label(local name)`: the bundled vocabulary's,
/// then those the workspace defines or uses, of those only the `best` when
/// given (the others cannot be among the first [`LIMIT`] after sorting).
#[allow(clippy::too_many_arguments)]
pub(crate) fn namespace_terms(
    k: &Knowledge,
    ns: &str,
    local: &str,
    slot: Slot,
    label: &dyn Fn(&str) -> String,
    import: Option<(String, String)>,
    best: Option<Best>,
    fits: Fits,
) -> Vec<Candidate> {
    namespace_terms_where(k, ns, local, slot, label, import, best, fits, &is_pn_local)
}

/// [`namespace_terms`], checking each workspace local name with
/// `valid_local` instead of Turtle's `PN_LOCAL`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn namespace_terms_where(
    k: &Knowledge,
    ns: &str,
    local: &str,
    slot: Slot,
    label: &dyn Fn(&str) -> String,
    import: Option<(String, String)>,
    best: Option<Best>,
    fits: Fits,
    valid_local: &dyn Fn(&str) -> bool,
) -> Vec<Candidate> {
    let terms = k.terms_in(ns);
    namespace_terms_of(
        k,
        ns,
        terms,
        local,
        slot,
        label,
        import,
        best,
        fits,
        valid_local,
    )
}

/// [`namespace_terms_where`] with `terms`, the workspace's terms of `ns`
/// ([`Knowledge::terms_in`]), asked for before: with those of other
/// namespaces ([`Knowledge::terms_by_namespace`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn namespace_terms_of(
    k: &Knowledge,
    ns: &str,
    terms: Vec<Iri>,
    local: &str,
    slot: Slot,
    label: &dyn Fn(&str) -> String,
    import: Option<(String, String)>,
    best: Option<Best>,
    fits: Fits,
    valid_local: &dyn Fn(&str) -> bool,
) -> Vec<Candidate> {
    let mut cands = Vec::new();
    let mut seen: FxHashSet<String> = FxHashSet::default();
    if let Some(v) = VOCABS.by_namespace(ns) {
        for t in v.terms() {
            if !fuzzy(local, &t.local) {
                continue;
            }
            seen.insert(t.local.clone());
            if !fits(&format!("{ns}{}", t.local), Known::Vocab(t.kind)) {
                continue;
            }
            cands.push(Candidate {
                tier: ranking::NONE,
                label: label(&t.local),
                kind: term_item_kind(t.kind),
                detail: if t.label.is_empty() {
                    format!("{}{}", ns, t.local)
                } else {
                    t.label.clone()
                },
                iri: Some(format!("{ns}{}", t.local)),
                rank: rank(slot, t.kind) + if t.deprecated { 5 } else { 0 },
                import: import.clone(),
            });
        }
    }
    // Terms the workspace defines or uses in this namespace, each with its
    // local name and [`finish`]'s key for it: rank, whether its label
    // starts with what was typed, the label's length.
    let affix = label("");
    // The cut needs the labels to be `label(local name)` with something
    // fixed before the local name; it keeps them all otherwise.
    let best = best.filter(|_| label("zz") == format!("{affix}zz"));
    let lower = best.map(|b| lower_typed(b.typed)).unwrap_or_default();
    let mut rows = Vec::new();
    for iri in terms {
        let Some(l) = iri.as_str().strip_prefix(ns) else {
            continue;
        };
        if l.is_empty() || seen.contains(l) || !valid_local(l) || !fuzzy(local, l) {
            continue;
        }
        if !fits(&iri, Known::Workspace(iri)) {
            continue;
        }
        let kind = guess_kind(k, &iri);
        let starts = best.is_some() && label_starts_with(&affix, l, &lower);
        rows.push(((rank(slot, kind), !starts, l.len()), l, iri, kind));
    }
    if let Some(best) = best {
        keep_best_by(&mut rows, best, |r| r.2, |a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    }
    for (_, l, iri, kind) in rows {
        let name = k.label(&iri);
        labelled();
        cands.push(Candidate {
            tier: ranking::NONE,
            label: label(l),
            kind: match kind {
                TermKind::Class => CompletionItemKind::CLASS,
                TermKind::Property => CompletionItemKind::PROPERTY,
                TermKind::Individual => CompletionItemKind::REFERENCE,
            },
            detail: name.unwrap_or(&iri).to_string(),
            iri: Some(iri.to_string()),
            rank: rank(slot, kind),
            import: import.clone(),
        });
    }
    cands
}

/// Whether the label `affix` + `l` starts with `lower` where [`finish`]
/// compares it: after its first colon.
fn label_starts_with(affix: &str, l: &str, lower: &str) -> bool {
    match affix.split_once(':') {
        Some((_, "")) => starts_with_lowercase(l, lower),
        None if affix.is_empty() || l.contains(':') => starts_with_lowercase(local_of(l), lower),
        _ => starts_with_lowercase(local_of(&format!("{affix}{l}")), lower),
    }
}

/// Drops from `rows`, one long list of candidates, those [`finish`] would
/// cut: all but the best [`LIMIT`] + 1 by `order` (its order on them) and
/// those `best` says are promoted, which come first.
fn keep_best_by<R>(
    rows: &mut Vec<R>,
    best: Best,
    iri: impl Fn(&R) -> Iri,
    order: impl Fn(&R, &R) -> std::cmp::Ordering,
) {
    if rows.len() <= LIMIT + 1 {
        return;
    }
    let (mut kept, mut rest): (Vec<R>, Vec<R>) = std::mem::take(rows)
        .into_iter()
        .partition(|r| (best.promoted)(iri(r)));
    if rest.len() > LIMIT + 1 {
        rest.select_nth_unstable_by(LIMIT + 1, order);
        rest.truncate(LIMIT + 1);
    }
    kept.append(&mut rest);
    *rows = kept;
}

/// The lower-cased last part of what was typed, as [`finish`] compares.
fn lower_typed(typed: &str) -> String {
    typed.rsplit(':').next().unwrap_or("").to_lowercase()
}

/// Prefixes matching `typed`: those in scope, then the well-known ones not
/// declared yet (added on accept; with nothing typed only when
/// `well_known_when_empty`).
pub(crate) fn prefix_candidates(
    cands: &mut Vec<Candidate>,
    typed: &str,
    prefixes: &PrefixMap,
    directive: Directive,
    well_known_when_empty: bool,
) {
    let mut pfx_seen: FxHashSet<String> = FxHashSet::default();
    for (p, ns) in prefixes {
        if fuzzy(typed, p) {
            pfx_seen.insert(p.clone());
            cands.push(Candidate::plain(
                format!("{p}:"),
                CompletionItemKind::MODULE,
                ns.clone(),
                2,
            ));
        }
    }
    for v in &VOCABS.all {
        if !pfx_seen.contains(v.prefix)
            && (!typed.is_empty() || well_known_when_empty)
            && v.prefix.starts_with(typed)
        {
            cands.push(Candidate {
                import: Some((v.prefix.to_string(), v.namespace.to_string())),
                ..Candidate::plain(
                    format!("{}:", v.prefix),
                    CompletionItemKind::MODULE,
                    format!("{} (adds {directive})", v.namespace),
                    4,
                )
            });
        }
    }
}

/// The prefix names that match `typed` (its `:` aside), for the name of a
/// prefix declaration: those in scope and the well-known ones, which
/// declare nothing.
pub(crate) fn prefix_names(cands: &mut Vec<Candidate>, typed: &str, prefixes: &PrefixMap) {
    let from = cands.len();
    let name = typed.strip_suffix(':').unwrap_or(typed);
    prefix_candidates(cands, name, prefixes, "", true);
    for c in &mut cands[from..] {
        if let Some((_, ns)) = c.import.take() {
            c.detail = ns;
        }
    }
}

/// Resources described in the workspace whose local name matches `typed`,
/// written with the document's prefixes (subject, object and class slots,
/// once something is typed), of those only the `best` when given. The
/// local name is matched as split, before a label is built.
pub(crate) fn described_candidates(
    cands: &mut Vec<Candidate>,
    typed: &str,
    slot: Slot,
    k: &Knowledge,
    prefixes: &PrefixMap,
    best: Option<Best>,
) {
    if typed.is_empty() || !matches!(slot, Slot::Subject | Slot::Object | Slot::Class) {
        return;
    }
    let shortener = Shortener::new(prefixes);
    let lower = best.map(|b| lower_typed(b.typed)).unwrap_or_default();
    // Each with [`finish`]'s key: all are the same tier and rank, so whether
    // the local name starts with what was typed, and the label's length.
    let mut rows: Vec<((bool, usize), &str, &'static str, Iri)> = Vec::new();
    for iri in k.described_terms() {
        if let Some((name, local)) = shortener.split(iri.as_str())
            && fuzzy(typed, local)
        {
            let starts = best.is_some() && starts_with_lowercase(local, &lower);
            rows.push(((!starts, name.len() + 1 + local.len()), name, local, iri));
        }
    }
    if let Some(best) = best {
        // Ties go by the label `name:local`, compared as one string.
        keep_best_by(
            &mut rows,
            best,
            |r| r.3,
            |a, b| {
                a.0.cmp(&b.0).then_with(|| {
                    let x = a.1.bytes().chain(*b":").chain(a.2.bytes());
                    x.cmp(b.1.bytes().chain(*b":").chain(b.2.bytes()))
                })
            },
        );
    }
    for (_, name, local, iri) in rows {
        labelled();
        cands.push(Candidate {
            tier: ranking::NONE,
            label: format!("{name}:{local}"),
            kind: CompletionItemKind::REFERENCE,
            detail: k.label(&iri).unwrap_or(&iri).to_string(),
            iri: Some(iri.to_string()),
            rank: 3,
            import: None,
        });
    }
}

/// Vocabulary terms by local name ("Pers" -> foaf:Person) that `fits`
/// keeps, from namespaces in scope plus the common vocabularies (those add
/// their prefix on accept); from two characters typed.
pub(crate) fn local_name_candidates(
    cands: &mut Vec<Candidate>,
    typed: &str,
    slot: Slot,
    prefixes: &PrefixMap,
    fits: Fits,
) {
    if typed.chars().count() < 2 {
        return;
    }
    let lower = typed.to_lowercase();
    let mut seen_ns = FxHashSet::default();
    // Each with the namespace its prefix stands for: the vocabulary's, or
    // another spelling of it.
    let in_scope = prefixes.iter().filter_map(|(p, ns)| {
        VOCABS
            .by_namespace(ns)
            .map(|v| (p.clone(), ns.as_str(), v, None))
    });
    let common = COMMON.iter().filter_map(|p| VOCABS.by_prefix(p)).map(|v| {
        (
            v.prefix.to_string(),
            v.namespace,
            v,
            Some((v.prefix.to_string(), v.namespace.to_string())),
        )
    });
    for (pfx, ns, v, import) in in_scope.chain(common) {
        // A common vocabulary already bound under another name is covered by in_scope.
        if !seen_ns.insert(v.namespace) || (import.is_some() && prefixes.contains_key(&pfx)) {
            continue;
        }
        for t in v.terms().iter().filter(|t| {
            t.local.to_lowercase().starts_with(&lower)
                && fits(&format!("{ns}{}", t.local), Known::Vocab(t.kind))
        }) {
            let iri = format!("{ns}{}", t.local);
            cands.push(Candidate {
                tier: ranking::NONE,
                label: format!("{pfx}:{}", t.local),
                kind: term_item_kind(t.kind),
                detail: if t.label.is_empty() {
                    iri.clone()
                } else {
                    t.label.clone()
                },
                iri: Some(iri),
                rank: rank(slot, t.kind) + 2 + u8::from(t.deprecated) * 5,
                import: import.clone(),
            });
        }
    }
}

/// The IRI of the reference that holds `offset` when nothing else names it:
/// the parse reads what is being typed as a term of the document, and to
/// offer it would only repeat it. Another reference in this or another
/// source, or a bundled vocabulary's term, keeps it a candidate.
pub(crate) fn typed_term(a: &Analysis, k: &Knowledge, offset: u32) -> Option<Iri> {
    let r = a.ref_at(offset)?;
    let elsewhere = VOCABS
        .lookup(&r.iri)
        .is_some_and(|(v, l)| v.term(l).is_some())
        || a.refs_of(&r.iri)
            .any(|o| o.span != r.span && !a.is_end_tag(o))
        || k.referenced_outside(&r.iri, &a.uri);
    (!elsewhere).then_some(r.iri)
}

/// Applies the ranking, drops the `typed` term ([`typed_term`]), sorts and
/// caps the candidates. Returns whether some were left out (by the cap or
/// by the ranking).
pub(crate) fn finish(
    cands: &mut Vec<Candidate>,
    ranked: ranking::Ranking,
    slot: Slot,
    typed: &str,
    k: &Knowledge,
    prefixes: &PrefixMap,
    typed_term: Option<Iri>,
) -> bool {
    let mut incomplete = apply_ranking(cands, ranked, slot, typed, k, prefixes);
    if let Some(t) = typed_term {
        let before = cands.len();
        cands.retain(|c| c.iri.as_deref() != Some(t.as_str()));
        // A list cut to one more than it shows ([`Best`]) may now hold just
        // as many as it shows.
        incomplete |= before > LIMIT && cands.len() < before;
    }
    let lower = typed.rsplit(':').next().unwrap_or("").to_lowercase();
    // Each candidate's sort key once, not at every comparison; ties keep the
    // order the candidates were found in.
    let keys: Vec<(u8, u8, bool, usize)> = cands
        .iter()
        .map(|c| {
            (
                c.tier,
                c.rank,
                !starts_with_lowercase(local_of(&c.label), &lower),
                c.label.len(),
            )
        })
        .collect();
    let order_of = |&a: &u32, &b: &u32| {
        let (x, y) = (a as usize, b as usize);
        (keys[x], &cands[x].label, x).cmp(&(keys[y], &cands[y].label, y))
    };
    let mut order: Vec<u32> = (0..cands.len() as u32).collect();
    if order.len() > LIMIT {
        // Only the first LIMIT are kept: find them, then sort just those.
        order.select_nth_unstable_by(LIMIT, order_of);
        order.truncate(LIMIT);
        incomplete = true;
    }
    order.sort_unstable_by(order_of);
    let mut found: Vec<Option<Candidate>> = cands.drain(..).map(Some).collect();
    cands.extend(order.iter().filter_map(|&i| found[i as usize].take()));
    incomplete
}

/// Whether `local`, lower-cased, starts with `lower` (already lower-cased).
fn starts_with_lowercase(local: &str, lower: &str) -> bool {
    if local.is_ascii() && lower.is_ascii() {
        local
            .as_bytes()
            .get(..lower.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(lower.as_bytes()))
    } else {
        local.to_lowercase().starts_with(lower)
    }
}

/// The completion items, in the candidates' order, replacing `replace`. A
/// candidate whose prefix is not declared gets `import_edit(name, namespace)`
/// as an additional edit, when it has one, made once per prefix: up to
/// [`LIMIT`] terms share it, and a SPARQL one lexes the text around it.
/// Items for terms carry `data.iri` for [`resolve`].
pub(crate) fn items<E: Into<Option<TextEdit>>>(
    cands: Vec<Candidate>,
    replace: Range,
    prefixes: &PrefixMap,
    directive: Directive,
    import_edit: impl Fn(&str, &str) -> E,
) -> Vec<CompletionItem> {
    let mut edits: FxHashMap<(String, String), Option<TextEdit>> = FxHashMap::default();
    cands
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let additional = c
                .import
                .as_ref()
                .filter(|(p, _)| !prefixes.contains_key(p))
                .and_then(|(p, ns)| {
                    let made = edits.entry((p.clone(), ns.clone()));
                    made.or_insert_with(|| import_edit(p, ns).into()).clone()
                })
                .map(|e| vec![e]);
            CompletionItem {
                filter_text: Some(c.label.clone()),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range: replace,
                    new_text: c.label.clone(),
                })),
                label: c.label,
                kind: Some(c.kind),
                label_details: additional.as_ref().map(|_| CompletionItemLabelDetails {
                    detail: None,
                    description: Some(format!("+{directive}")),
                }),
                detail: Some(c.detail),
                sort_text: Some(format!("{i:04}")),
                additional_text_edits: additional,
                data: c.iri.map(|iri| json!({ "iri": iri })),
                ..Default::default()
            }
        })
        .collect()
}

/// The items whose edit is `replace`, which ends at byte `end` of `text`
/// where a token starts that they would join (`true2020`, `:Pump"pump"`):
/// each is written with a space after it. Not a prefix (`ex:`): half a
/// name, typed on from its end.
pub(crate) fn spaced(items: &mut [CompletionItem], replace: Range, text: &str, end: usize) {
    let joins = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '"' | '\'');
    if !text[end..].starts_with(joins) {
        return;
    }
    for item in items {
        if let Some(CompletionTextEdit::Edit(e)) = &mut item.text_edit
            && e.range == replace
            && !e.new_text.ends_with(':')
        {
            e.new_text.push(' ');
        }
    }
}

/// Leaves out `rdf:langString`, at a literal's datatype: its language is
/// the literal's tag, and a literal with a datatype has none.
pub(crate) fn no_lang_string(items: &mut Vec<CompletionItem>) {
    const LANG_STRING: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#langString";
    items.retain(|i| i.data.as_ref().and_then(|d| d["iri"].as_str()) != Some(LANG_STRING));
}

/// Fill in documentation lazily so the list itself stays small.
pub(crate) fn resolve(mut item: CompletionItem, k: &Knowledge) -> CompletionItem {
    let Some(iri) = item
        .data
        .as_ref()
        .and_then(|d| d["iri"].as_str())
        .map(str::to_string)
    else {
        return item;
    };
    if let Some(md) = super::hover::describe_iri(&iri, &item.label, k, &Default::default()) {
        item.documentation = Some(Documentation::MarkupContent(MarkupContent {
            kind: MarkupKind::Markdown,
            value: md,
        }));
    }
    item
}

/// Tag candidates the ranking knows about, and add the ranked ones that are
/// not candidates yet (with nothing typed there are few). Returns whether
/// the ranking left some out.
fn apply_ranking(
    cands: &mut Vec<Candidate>,
    ranked: ranking::Ranking,
    slot: Slot,
    typed: &str,
    k: &Knowledge,
    prefixes: &PrefixMap,
) -> bool {
    if ranked.iris.is_empty() && ranked.literals.is_empty() {
        return ranked.truncated;
    }
    let mut present: FxHashSet<Iri> = FxHashSet::default();
    for c in cands.iter_mut() {
        let Some(iri) = c.iri.as_deref().and_then(Iri::get) else {
            continue;
        };
        present.insert(iri);
        if let Some(h) = ranked.iris.get(&iri) {
            c.tier = h.tier;
            if let Some(d) = &h.detail {
                c.detail = d.clone();
            }
        }
    }
    let wanted = |label: &str| match typed.split_once(':') {
        Some((p, local)) => label
            .strip_prefix(p)
            .and_then(|l| l.strip_prefix(':'))
            .is_some_and(|l| fuzzy(local, l)),
        None => fuzzy(typed, local_of(label)),
    };
    for (iri, h) in &ranked.iris {
        if present.contains(iri) {
            continue;
        }
        let (label, import) = written(iri, prefixes);
        if !wanted(&label) {
            continue;
        }
        let vocab = VOCABS
            .lookup(iri)
            .and_then(|(v, l)| v.term(l))
            .filter(|t| !t.label.is_empty());
        let detail = h.detail.clone().unwrap_or_else(|| {
            k.label(iri)
                .or(vocab.map(|t| t.label.as_str()))
                .unwrap_or(iri)
                .to_string()
        });
        cands.push(Candidate {
            tier: h.tier,
            label,
            kind: if slot == Slot::Predicate {
                CompletionItemKind::PROPERTY
            } else if h.enumerated {
                CompletionItemKind::ENUM_MEMBER
            } else {
                CompletionItemKind::REFERENCE
            },
            detail,
            iri: Some(iri.to_string()),
            rank: 0,
            import,
        });
    }
    for (text, detail) in ranked.literals {
        if typed.is_empty() || fuzzy(typed, &text) {
            cands.push(Candidate {
                tier: ranking::REQUIRED,
                label: text,
                kind: CompletionItemKind::VALUE,
                detail,
                iri: None,
                rank: 0,
                import: None,
            });
        }
    }
    ranked.truncated
}

/// How to write `iri` here: with a prefix in scope, else with a well-known
/// vocabulary's prefix (added on accept), else in full.
fn written(iri: &str, prefixes: &PrefixMap) -> (String, Option<(String, String)>) {
    if let Some(short) = shorten(iri, prefixes) {
        return (short, None);
    }
    if let Some((v, ns, local)) = VOCABS.split(iri)
        && !prefixes.contains_key(v.prefix)
        && is_pn_local(local)
    {
        return (
            format!("{}:{local}", v.prefix),
            Some((v.prefix.to_string(), ns.to_string())),
        );
    }
    (format!("<{iri}>"), None)
}

/// Whether `iri` could match what was typed, without building its label.
pub(crate) fn may_match(iri: &str, typed: &str, prefixes: &PrefixMap) -> bool {
    match typed.split_once(':') {
        Some((p, local)) => prefixes
            .get(p)
            .is_some_and(|ns| iri.starts_with(ns.as_str()) && fuzzy(local, &iri[ns.len()..])),
        None => fuzzy(typed, &iri[split_namespace(iri).0.len()..]),
    }
}

fn local_of(label: &str) -> &str {
    label.split_once(':').map_or(label, |x| x.1)
}

fn rank(slot: Slot, kind: TermKind) -> u8 {
    match (slot, kind) {
        (Slot::Class, TermKind::Class) | (Slot::Predicate, TermKind::Property) => 0,
        (Slot::Object | Slot::Subject, TermKind::Individual) => 0,
        (Slot::Object | Slot::Subject | Slot::Datatype, _) => 1,
        _ => 2,
    }
}

/// A class or a property by its types or its `rdfs:subClassOf` and
/// `rdfs:subPropertyOf` statements, a property where it is a predicate,
/// else an individual. A node shape is offered as a class.
fn guess_kind(k: &Knowledge, iri: &crate::syntax::Iri) -> TermKind {
    use crate::knowledge::{TERM_CLASS, TERM_PROPERTY, types_kind};
    let types = k.types(iri);
    let bits = types_kind(&types) | k.term_kind(iri);
    if bits & TERM_CLASS != 0 || types.contains(&crate::shacl::vocab::get().node_shape) {
        TermKind::Class
    } else if bits & TERM_PROPERTY != 0 || k.used_as_predicate(iri) {
        TermKind::Property
    } else {
        TermKind::Individual
    }
}

/// What belongs at the cursor: the kind of term, and whether a directive
/// may start there (a statement's start, outside a TriG graph block).
#[derive(Clone, Copy)]
struct Place {
    slot: Slot,
    directive: bool,
}

/// A bracket open before the cursor, and what it takes next.
struct Level {
    open: Kind,
    /// Terms written since the start, the `;` or the `,`: 0 subject,
    /// 1 predicate, 2 object, 3 past the object. A collection reads none.
    at: u8,
    /// The last predicate's token.
    predicate: Option<Token>,
}

/// The place at `offset`, from one walk over the tokens of the statement
/// that holds it: from its start (after a `.`, a `{` or `}`, or a
/// directive and its operands), with a level for each `[ ]`, `( )`,
/// `<< >>`, `<<( )>>` and `{| |}` open at the cursor. `None` where no term
/// can come: past an object, or past a TriG graph name before its `{`.
fn place_at(a: &Analysis, offset: u32) -> Option<Place> {
    let toks = a.tokens();
    let end = toks.partition_point(|t| t.end <= offset);
    let boundary = toks[..end].iter().rposition(|t| {
        matches!(t.kind, Kind::Dot | Kind::LBrace | Kind::RBrace) || is_directive(t.kind)
    });
    let in_graph = boundary.is_some_and(|i| match toks[i].kind {
        Kind::LBrace => true,
        Kind::Dot => in_graph_block(a, offset),
        _ => false,
    });
    let mut walk = boundary.map_or(0, |i| i + 1)..end;
    // The search back for the boundary and the walk forward read these.
    #[cfg(test)]
    WALKED.with(|w| w.set(w.get() + 2 * (end - walk.start)));
    // A directive's operands: SPARQL's forms end with no `.`.
    if let Some(i) = boundary.filter(|&i| is_directive(toks[i].kind)) {
        let operands = match toks[i].kind {
            Kind::PrefixDirective | Kind::SparqlPrefix => 2,
            _ => 1,
        };
        for _ in 0..operands {
            if let Some(j) = walk.clone().find(|&j| toks[j].kind != Kind::Comment)
                && matches!(
                    toks[j].kind,
                    Kind::PName | Kind::Iri | Kind::String | Kind::Error
                )
            {
                walk.start = j + 1;
            }
        }
    }
    let top = |open| Level {
        open,
        at: 0,
        predicate: None,
    };
    let mut levels = vec![top(Kind::Dot)];
    // After `^^`, `~` or `GRAPH` the next term is no term of the triple.
    let mut aside: Option<Kind> = None;
    for t in &toks[walk] {
        let level = levels.last_mut().expect("the statement's level");
        // The reifier after `~` is optional: what may follow it ends it.
        let ends = matches!(t.kind, Kind::Semicolon | Kind::Comma | Kind::LAnnotation)
            || matches!(t.kind, Kind::RParen | Kind::RTriple | Kind::RTripleTerm)
            || matches!(t.kind, Kind::RBracket | Kind::RAnnotation);
        if ends && aside == Some(Kind::Tilde) {
            aside = None;
        }
        match t.kind {
            Kind::Comment | Kind::LangTag => {}
            Kind::Caret2 | Kind::Tilde | Kind::Graph => aside = Some(t.kind),
            Kind::Semicolon => level.at = 1,
            Kind::Comma => level.at = 2,
            Kind::LBracket | Kind::LAnnotation => levels.push(Level {
                at: 1,
                ..top(t.kind)
            }),
            Kind::LParen | Kind::LTriple | Kind::LTripleTerm => levels.push(top(t.kind)),
            Kind::RBracket
            | Kind::RParen
            | Kind::RTriple
            | Kind::RTripleTerm
            | Kind::RAnnotation => {
                if levels.len() > 1 {
                    levels.pop();
                }
                if t.kind != Kind::RAnnotation {
                    term(
                        levels.last_mut().expect("the statement's level"),
                        *t,
                        &mut aside,
                    );
                }
            }
            _ => term(level, *t, &mut aside),
        }
    }
    let level = levels.last().expect("the statement's level");
    let slot = match (aside, level.open, level.at) {
        (Some(Kind::Caret2), ..) => Slot::Datatype,
        // A graph name or a reifier: an IRI or a blank node.
        (Some(Kind::Graph | Kind::Tilde), ..) => Slot::Subject,
        (Some(_), ..) | (_, Kind::LParen, _) => Slot::Object,
        (_, _, 3) => return None,
        (_, _, 0) => Slot::Subject,
        (_, _, 2) if level.predicate.is_some_and(|p| is_rdf_type(a, p)) => Slot::Class,
        (_, _, 2) => Slot::Object,
        _ => Slot::Predicate,
    };
    Some(Place {
        slot,
        directive: slot == Slot::Subject && aside.is_none() && levels.len() == 1 && !in_graph,
    })
}

/// A term `t` read on `level`: the next place, or the datatype, reifier or
/// graph name `aside` waits for.
fn term(level: &mut Level, t: Token, aside: &mut Option<Kind>) {
    if let Some(kind) = aside.take() {
        // A graph name: its `{` comes next.
        if kind == Kind::Graph {
            level.at = 3;
        }
        return;
    }
    if level.open == Kind::LParen {
        return;
    }
    if level.at == 1 {
        level.predicate = Some(t);
    }
    level.at = (level.at + 1).min(3);
}

/// Whether the predicate token `p` is `a` or names `rdf:type`.
fn is_rdf_type(a: &Analysis, p: Token) -> bool {
    p.kind == Kind::A || a.ref_at(p.start).is_some_and(|r| r.iri == RDF_TYPE)
}

fn is_directive(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::PrefixDirective
            | Kind::BaseDirective
            | Kind::VersionDirective
            | Kind::SparqlPrefix
            | Kind::SparqlBase
            | Kind::SparqlVersion
    )
}

/// Whether `offset` is in a TriG graph block, closed or not.
fn in_graph_block(a: &Analysis, offset: u32) -> bool {
    let graphs = &a.parsed.graphs;
    let i = graphs.partition_point(|g| g.span.start < offset);
    i > 0 && {
        let g = &graphs[i - 1].span;
        offset < g.end || a.text.as_bytes()[g.end as usize - 1] != b'}'
    }
}

fn is_word_char(c: char) -> bool {
    is_pn_chars(c) || c == ':' || c == '.' || c == '@' || c == '%' || c == '\\'
}

fn word_start(text: &str, offset: usize) -> usize {
    let mut s = offset;
    for (i, c) in text[..offset].char_indices().rev() {
        if is_word_char(c) {
            s = i;
        } else {
            break;
        }
    }
    // A trailing '.' that ends a statement is not part of the word.
    s
}

/// Case-insensitive subsequence match; empty query matches everything.
pub(crate) fn fuzzy(query: &str, cand: &str) -> bool {
    let mut it = cand.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .flat_map(char::to_lowercase)
        .all(|q| it.any(|c| c == q))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::knowledge::Source;
    use std::sync::Arc;

    const SHAPES: &str = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                          @prefix ex: <http://example.com/> .\n\
                          ex:P sh:declare [ sh:prefix \"my\" ; sh:namespace \"http://example.com/my#\" ] .\n\
                          ex:S sh:sparql [ sh:prefixes ex:P ; sh:select \"\"\"\n\
                          \x20 SELECT $this WHERE {\n\
                          \x20   $this ex:next ?n .\n\
                          \x20   \n\
                          \x20 }\"\"\" ] .\n\
                          ex:T a sh:NodeShape ; \n";

    /// The completion at the end of the first `needle` of `text`, as
    /// (label, edit range).
    fn complete_at(text: &str, needle: &str) -> Vec<(String, Range)> {
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let offset = (text.find(needle).unwrap() + needle.len()) as u32;
        let pos = a.position(Encoding::Utf16, offset);
        let items = match complete(&a, &k, Encoding::Utf16, pos) {
            CompletionResponse::Array(items) => items,
            CompletionResponse::List(l) => l.items,
        };
        items
            .into_iter()
            .map(|i| {
                let Some(CompletionTextEdit::Edit(e)) = i.text_edit else {
                    panic!("{} has no edit", i.label)
                };
                (i.label, e.range)
            })
            .collect()
    }

    /// Oracle finding (glue): an item written where a token starts at the
    /// cursor is spaced from it, not joined to it (`true2020`).
    #[test]
    fn an_item_is_not_joined_to_the_token_at_the_cursor() {
        let text = "@prefix ex: <http://example.org/> .\nex:s ex:p 2020 .\n";
        let items = items_at(text, "ex:p ");
        let item = items.iter().find(|i| i.label == "true").expect("true");
        let Some(CompletionTextEdit::Edit(e)) = &item.text_edit else {
            panic!("no edit")
        };
        assert_eq!(e.new_text, "true ");
        // Oracle (Neon review): a prefix is half a name, which the user
        // types on from its end: no space after it.
        let item = items.iter().find(|i| i.label == "ex:").expect("ex:");
        let Some(CompletionTextEdit::Edit(e)) = &item.text_edit else {
            panic!("no edit")
        };
        assert_eq!(e.new_text, "ex:");
        // Before a delimiter, no space.
        let items = items_at(
            "@prefix ex: <http://example.org/> .\nex:s ex:p .\n",
            "ex:p ",
        );
        let item = items.iter().find(|i| i.label == "true").expect("true");
        let Some(CompletionTextEdit::Edit(e)) = &item.text_edit else {
            panic!("no edit")
        };
        assert_eq!(e.new_text, "true");
    }

    /// The items offered at the end of the first `needle` of `text`.
    fn items_at(text: &str, needle: &str) -> Vec<CompletionItem> {
        let a = Arc::new(Analysis::new(
            "file:///w/doc.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/doc.ttl", Source::Open, a.clone());
        let offset = (text.find(needle).unwrap() + needle.len()) as u32;
        let pos = a.position(Encoding::Utf16, offset);
        match complete(&a, &k, Encoding::Utf16, pos) {
            CompletionResponse::Array(items) => items,
            CompletionResponse::List(l) => l.items,
        }
    }

    #[test]
    fn each_prefix_import_is_made_once_for_all_its_terms() {
        let term = |label: &str, p: &str| Candidate {
            tier: 0,
            label: label.into(),
            kind: CompletionItemKind::PROPERTY,
            detail: String::new(),
            iri: None,
            rank: 0,
            import: Some((p.into(), format!("http://e/{p}/"))),
        };
        let cands = vec![term("a:x", "a"), term("b:y", "b"), term("a:z", "a")];
        let made = std::cell::Cell::new(0);
        let items = items(
            cands,
            Range::default(),
            &PrefixMap::default(),
            "@prefix",
            |p, ns| {
                made.set(made.get() + 1);
                TextEdit::new(Range::default(), format!("{p} {ns}"))
            },
        );
        assert_eq!(made.get(), 2);
        let added: Vec<_> = items
            .iter()
            .map(|i| {
                i.additional_text_edits.as_ref().unwrap()[0]
                    .new_text
                    .as_str()
            })
            .collect();
        assert_eq!(added, ["a http://e/a/", "b http://e/b/", "a http://e/a/"]);
    }

    /// An item's label, read with the prefixes in scope and the one it
    /// adds, is its IRI: the namespace the IRI has, not its vocabulary's
    /// other spelling of it.
    #[test]
    fn a_completion_writes_the_namespace_its_iri_has() {
        // Ranked: the only value the shape allows is the https spelling.
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    @prefix ex: <http://example.org/> .\n\
                    ex:S a sh:NodeShape ; sh:targetClass ex:C ;\n\
                    \x20 sh:property [ sh:path ex:p ; sh:in ( <https://schema.org/Person> ) ] .\n\
                    ex:x a ex:C ; ex:p \n";
        let items = items_at(text, "ex:C ; ex:p ");
        let person = items
            .iter()
            .find(|i| i.data == Some(json!({ "iri": "https://schema.org/Person" })))
            .expect("the allowed value");
        assert_eq!(person.label, "schema:Person");
        let added = person.additional_text_edits.as_ref().expect("a prefix");
        assert_eq!(
            added[0].new_text,
            "@prefix schema: <https://schema.org/> .\n"
        );
    }

    /// Under a prefix declared as a vocabulary's other spelling of its
    /// namespace, a term is that prefix's: its IRI is in that spelling,
    /// found by local name or after the prefix.
    #[test]
    fn a_term_under_another_spelling_of_its_namespace_has_that_iri() {
        let text = "@prefix s: <https://schema.org/> .\n<http://e/x> a Perso";
        for needle in ["a Perso", "a s:Perso"] {
            let text = text.replace("a Perso", needle);
            let items = items_at(&text, needle);
            let person = items.iter().find(|i| i.label == "s:Person").unwrap();
            assert_eq!(
                person.data,
                Some(json!({ "iri": "https://schema.org/Person" })),
                "{needle}"
            );
        }
    }

    #[test]
    fn a_prefix_declared_only_further_down_is_added_at_the_cursor() {
        let foaf = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n";
        let below = format!("<http://e/a> <http://e/p> foaf:Pers\n{foaf}");
        let items = items_at(&below, "foaf:Pers");
        let person = items.iter().find(|i| i.label == "foaf:Person").unwrap();
        let added = person
            .additional_text_edits
            .as_ref()
            .expect("a declaration");
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].new_text, foaf);
        assert_eq!(added[0].range.start, Position::new(0, 0));
        // Declared above the cursor: nothing to add.
        let above = format!("{foaf}<http://e/a> <http://e/p> foaf:Pers\n");
        let items = items_at(&above, "foaf:Pers");
        let person = items.iter().find(|i| i.label == "foaf:Person").unwrap();
        assert!(person.additional_text_edits.is_none());
    }

    #[test]
    fn completion_never_writes_a_name_turtle_cannot_read() {
        let text = "@prefix ex: <http://example.org/> .\n<http://example.org/-x> a ex:Thing .\nex:s ex:p ex:";
        let items = items_at(text, "ex:s ex:p ex:");
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"ex:Thing"), "{labels:?}");
        assert!(!labels.contains(&"ex:-x"), "{labels:?}");
    }

    /// The edit of the item `label` offered at the end of `needle`, applied.
    fn accepted(text: &str, needle: &str, label: &str) -> String {
        let a = Analysis::new(
            "file:///w/doc.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        );
        let item = items_at(text, needle)
            .into_iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("no {label}"));
        let Some(CompletionTextEdit::Edit(e)) = item.text_edit else {
            panic!("{label} has no edit")
        };
        crate::features::refactor::apply(&a, Encoding::Utf16, &[e])
    }

    /// In an IRI, a prefixed name would be read as an IRI of its own scheme.
    #[test]
    fn nothing_is_offered_inside_an_iri() {
        let text = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a <Per> .\n";
        assert_eq!(items_at(text, "a <Per"), []);
        assert_eq!(items_at(text, "a <"), []);
        let open = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a <Per";
        assert_eq!(items_at(open, "a <Per"), []);
    }

    /// Story 21: a comment is no place for a term, and an item accepted
    /// there would add a prefix to the file.
    #[test]
    fn nothing_is_offered_inside_a_comment() {
        for text in [
            "<s> <p> <o> .\n# see foaf:na",
            "<s> <p> <o> .\n# see foaf:na\n<s> <p> <o> .\n",
            "<s> <p> <o> . # see foaf:na and more\n",
        ] {
            assert_eq!(items_at(text, "# see foaf:na"), [], "{text:?}");
            assert_eq!(items_at(text, "# see "), [], "{text:?}");
        }
    }

    /// Story 22: nor a string not closed yet, short or long.
    #[test]
    fn nothing_is_offered_in_a_string_being_typed() {
        for text in [
            "<s> <http://www.w3.org/2000/01/rdf-schema#label> \"foaf:na",
            "<s> <http://www.w3.org/2000/01/rdf-schema#label> \"foaf:na\n<s> <p> <o> .\n",
            "<s> <http://www.w3.org/2000/01/rdf-schema#label> '''foaf:na",
            "<s> <http://www.w3.org/2000/01/rdf-schema#label> \"\"\"see\nfoaf:na",
        ] {
            assert_eq!(items_at(text, "foaf:na"), [], "{text:?}");
        }
    }

    /// A query being typed in a SHACL string not yet closed gets SPARQL
    /// completion, read from the opening quotes to the cursor: with each
    /// delimiter, at the end of the text or before more Turtle.
    #[test]
    fn a_query_in_a_string_not_yet_closed_gets_sparql_completion() {
        let head = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n";
        // What follows the cursor is never read: a backslash ending the
        // line, a tag or datatype on the next line, a bad escape or a CRLF.
        let tails = [
            "",
            "\n<urn:T> a sh:NodeShape .\n",
            "\\\n<urn:T> a sh:NodeShape .\n",
            "\n@en .\n",
            "\n^^<http://www.w3.org/2001/XMLSchema#string> .\n",
            "\n# C:\\Users\\alice\n<urn:T> a sh:NodeShape .\n",
            "\n# \\unit",
            "\r\n<urn:T> a sh:NodeShape .\r\n",
        ];
        for q in ["\"\"\"", "'''", "\"", "'"] {
            for tail in tails {
                let text = format!(
                    "{head}<urn:S> sh:select {q}SELECT $this WHERE {{ $this <urn:p> ?o . FI{tail}"
                );
                let labels: Vec<String> = items_at(&text, " FI")
                    .into_iter()
                    .map(|i| i.label)
                    .collect();
                assert_eq!(
                    labels.first().map(String::as_str),
                    Some("FILTER"),
                    "{text:?}: {labels:?}"
                );
                // The item completes the word and leaves the string open.
                let done = accepted(&text, " FI", "FILTER");
                assert_eq!(done, text.replacen(" FI", " FILTER", 1), "{text:?}");
            }
        }
    }

    /// Right after the opening quotes, a query starts; not inside the
    /// opening quotes of a long string.
    #[test]
    fn right_after_the_opening_quotes_a_query_starts() {
        for q in ["\"", "\"\"\""] {
            let text =
                format!("@prefix sh: <http://www.w3.org/ns/shacl#> .\n<urn:S> sh:select {q}");
            let labels: Vec<String> = items_at(&text, &format!("select {q}"))
                .into_iter()
                .map(|i| i.label)
                .collect();
            assert!(labels.iter().any(|l| l == "SELECT"), "{q}: {labels:?}");
        }
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n<urn:S> sh:select \"\"\"";
        assert_eq!(items_at(text, "select \"").len(), 0);
    }

    /// A cursor inside an escape of a string not yet closed gets nothing,
    /// as in a closed string: cut there, `\u46` would read as `F`.
    #[test]
    fn nothing_is_offered_inside_an_escape_of_an_open_query() {
        for q in ["\"", "\"\"\""] {
            for (text, needle) in [
                ("?o . \\u4600", "?o . \\u46"),
                ("?o . \\U00460000", "?o . \\U0046"),
                ("?o . \\u46", "?o . \\u46"),
                ("?o . \\", "?o . \\"),
            ] {
                let text = format!(
                    "@prefix sh: <http://www.w3.org/ns/shacl#> .\n<urn:S> sh:select {q}SELECT $this WHERE {{ $this <urn:p> {text}"
                );
                assert_eq!(items_at(&text, needle).len(), 0, "{text:?}");
            }
        }
    }

    /// A prefix line added to a short string not yet closed is escaped,
    /// after an escape before the cursor, and the string stays open.
    #[test]
    fn a_prefix_line_added_to_an_open_short_string_is_escaped() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    <urn:S> sh:select \"SELECT ?s WHERE { ?s <urn:p> \\\"x\\\" . ?s foaf:na";
        let a = Analysis::new(
            "file:///w/doc.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        );
        let item = items_at(text, "foaf:na")
            .into_iter()
            .find(|i| i.label == "foaf:name")
            .expect("foaf:name");
        let Some(CompletionTextEdit::Edit(main)) = item.text_edit else {
            panic!("no edit")
        };
        let mut edits = vec![main];
        edits.extend(item.additional_text_edits.into_iter().flatten());
        let done = crate::features::refactor::apply(&a, Encoding::Utf16, &edits);
        assert_eq!(
            done,
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
             <urn:S> sh:select \"PREFIX foaf: <http://xmlns.com/foaf/0.1/>\\n\\nSELECT ?s WHERE { ?s <urn:p> \\\"x\\\" . ?s foaf:name"
        );
    }

    /// What follows the cursor in a long string not yet closed is not read
    /// as the query: it may be the rest of the document.
    #[test]
    fn an_open_query_is_read_only_up_to_the_cursor() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    <urn:S> sh:select \"\"\"SELECT $this WHERE { $this <urn:p> ?seen . FILTER(?\n\
                    <urn:T> <urn:q> ?later .\n";
        let labels: Vec<String> = items_at(text, "FILTER(?")
            .into_iter()
            .map(|i| i.label)
            .collect();
        assert!(labels.iter().any(|l| l == "?seen"), "{labels:?}");
        assert!(!labels.iter().any(|l| l == "?later"), "{labels:?}");
    }

    /// A short string ends at its line: the Turtle on the next line is
    /// not read as the query, and gets what it gets below any other string
    /// not closed.
    #[test]
    fn below_an_open_short_string_the_query_ends() {
        let query = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                     <urn:S> sh:select \"SELECT $this WHERE { FI\n\
                     <urn:T> a FI";
        let label = query.replace("sh:select", "<urn:label>");
        let labels = |text: &str| -> Vec<String> {
            items_at(text, "a FI")
                .into_iter()
                .map(|i| i.label)
                .collect()
        };
        let got = labels(query);
        assert!(!got.iter().any(|l| l == "FILTER"), "{got:?}");
        assert_eq!(got, labels(&label));
    }

    /// The whole local name is replaced, past a dot inside it.
    #[test]
    fn a_completion_replaces_the_whole_local_name() {
        let text = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a foaf:Per.son .\n";
        assert_eq!(
            accepted(text, "a foaf:Per", "foaf:Person"),
            "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a foaf:Person .\n"
        );
        // A dot that ends the statement stays.
        let text = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a foaf:Per.\n";
        assert_eq!(
            accepted(text, "a foaf:Per", "foaf:Person"),
            "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a foaf:Person.\n"
        );
    }

    /// With nothing typed, the name or word that starts at the cursor is
    /// replaced; before a space or a dot, the item is inserted.
    #[test]
    fn with_nothing_typed_the_name_at_the_cursor_is_replaced() {
        let prefix = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n";
        for name in ["foaf:Per", "Per", "_:b", "_:", "café"] {
            let text = format!("{prefix}<s> a {name} .\n");
            assert_eq!(
                accepted(&text, "<s> a ", "foaf:"),
                format!("{prefix}<s> a foaf: .\n"),
                "{name}"
            );
        }
        let text = format!("{prefix}<s> a .\n");
        let got = complete_at(&text, "<s> a ");
        assert!(!got.is_empty());
        for (label, r) in got {
            assert_eq!(r.start, r.end, "{label}");
        }
    }

    /// What is typed is the whole name so far, past an escape: here
    /// `foaf:foo\/Per`, which no FOAF term matches. A scan that stops at
    /// the `/` would read `Per` and offer `foaf:Person` for it.
    #[test]
    fn the_typed_part_starts_where_the_name_does() {
        let text = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<s> a foaf:foo\\/Person .\n";
        assert_eq!(complete_at(text, "foaf:foo\\/Per"), []);
    }

    #[test]
    fn a_shacl_query_gets_sparql_completion() {
        let got = complete_at(SHAPES, "?n .\n    ");
        let labels: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
        for want in ["OPTIONAL", "FILTER", "MINUS", "my:"] {
            assert!(labels.contains(&want), "{want} not in {labels:?}");
        }
        assert!(!labels.contains(&"@prefix"), "{labels:?}");
        let line = SHAPES.lines().position(|l| l == "    ").unwrap() as u32;
        let (_, r) = got.iter().find(|g| g.0 == "OPTIONAL").unwrap();
        assert_eq!(
            *r,
            Range::new(Position::new(line, 4), Position::new(line, 4))
        );

        // The query's variables after `?`, with the range of what is typed.
        let filter = SHAPES.replace("?n .\n    \n", "?n .\n    FILTER (?\n");
        let got = complete_at(&filter, "FILTER (?");
        let labels: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
        assert!(
            labels.contains(&"?n") && labels.contains(&"?this"),
            "{labels:?}"
        );
        let line = filter
            .lines()
            .position(|l| l.ends_with("FILTER (?"))
            .unwrap() as u32;
        let (_, r) = got.iter().find(|g| g.0 == "?n").unwrap();
        assert_eq!(
            *r,
            Range::new(Position::new(line, 12), Position::new(line, 13))
        );

        // The terms of a prefix declared through sh:declare.
        let terms = SHAPES.replace("?n .\n    \n", "?n .\n    ?n my:\n")
            + "<http://example.com/my#knows> ex:p ex:o .\n";
        let got = complete_at(&terms, "?n my:");
        assert!(got.iter().any(|g| g.0 == "my:knows"), "{got:?}");
    }

    #[test]
    fn a_prefix_line_added_to_a_short_string_escapes_its_line_breaks() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    ex:S sh:select \"SELECT $this WHERE { $this foaf:na }\" .\n";
        let a = Analysis::new(
            "file:///w/s.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        );
        let offset = (text.find("foaf:na").unwrap() + 7) as u32;
        let pos = a.position(Encoding::Utf16, offset);
        let CompletionResponse::List(l) = complete(&a, &Knowledge::default(), Encoding::Utf16, pos)
        else {
            panic!()
        };
        let item = l.items.iter().find(|i| i.label == "foaf:name").unwrap();
        let add = &item.additional_text_edits.as_ref().unwrap()[0];
        assert!(
            add.new_text
                .starts_with("PREFIX foaf: <http://xmlns.com/foaf/0.1/>\\n"),
            "{:?}",
            add.new_text
        );
        assert!(!add.new_text.contains('\n'), "{:?}", add.new_text);
        let start = text.find("SELECT").unwrap() as u32;
        assert_eq!(add.range.start, a.position(Encoding::Utf16, start));
    }

    #[test]
    fn a_literal_completed_in_a_query_keeps_the_string_it_is_in() {
        let shape = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                     <urn:S> a sh:NodeShape ; sh:targetClass <urn:C> ;\n\
                     \x20 sh:property [ sh:path <urn:p> ; sh:in ( \"red\" \"c:\\\\d\" ) ] .\n";
        let query = "SELECT ?s WHERE { ?s a <urn:C> . ?s <urn:p>  }";
        let at = query.find("<urn:p> ").unwrap() + 8;
        for (open, close) in [
            ("\"", "\""),
            ("'", "'"),
            ("\"\"\"", "\"\"\""),
            ("'''", "'''"),
        ] {
            let text = format!("{shape}<urn:Q> sh:select {open}{query}{close} .\n");
            let a = Arc::new(Analysis::new(
                "file:///w/q.ttl".into(),
                &text,
                Arc::new(PrefixMap::default()),
                true,
            ));
            let mut k = Knowledge::default();
            k.set("file:///w/q.ttl", Source::Open, a.clone());
            let offset = (text.find(query).unwrap() + at) as u32;
            let CompletionResponse::List(l) =
                complete(&a, &k, Encoding::Utf16, a.position(Encoding::Utf16, offset))
            else {
                panic!()
            };
            for want in ["\"red\"", "\"c:\\\\d\""] {
                let item = l
                    .items
                    .iter()
                    .find(|i| i.label == want)
                    .unwrap_or_else(|| panic!("{open}: no {want} in {:?}", l.items));
                let Some(CompletionTextEdit::Edit(main)) = &item.text_edit else {
                    panic!("{want} has no edit")
                };
                let mut edits = vec![main.clone()];
                edits.extend(item.additional_text_edits.iter().flatten().cloned());
                let edited = crate::features::refactor::apply(&a, Encoding::Utf16, &edits);
                let parsed = crate::syntax::parse(
                    &edited,
                    &PrefixMap::default(),
                    crate::syntax::Syntax::Turtle,
                );
                assert!(
                    parsed.errors.is_empty(),
                    "{open}: {edited}\n{:?}",
                    parsed.errors
                );
                let t = parsed.triples.last().unwrap();
                let token = &edited[t.o_span.start as usize..t.o_span.end as usize];
                let expected = format!("{}{want}{}", &query[..at], &query[at..]);
                assert_eq!(
                    crate::syntax::strings::value(token),
                    expected,
                    "{open}: {edited}"
                );
            }
        }
    }

    #[test]
    fn outside_queries_completion_is_turtle() {
        let got = complete_at(SHAPES, "ex:T a sh:NodeShape ; ");
        let labels: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
        assert!(
            labels.contains(&"a") && labels.contains(&"sh:"),
            "{labels:?}"
        );
        assert!(!labels.contains(&"OPTIONAL"), "{labels:?}");
    }

    /// The labels offered at the `|` of `marked`, a document at `uri`, or
    /// at its `‸` where a `|` is the text's (`{|`).
    fn labels_in(uri: &str, marked: &str) -> Vec<String> {
        let mark = if marked.contains('‸') { '‸' } else { '|' };
        let at = marked.find(mark).expect("a cursor");
        let text = marked.replacen(mark, "", 1);
        let a = Arc::new(Analysis::new(uri.into(), &text, Arc::default(), true));
        let mut k = Knowledge::default();
        k.set(uri, Source::Open, a.clone());
        let pos = a.position(Encoding::Utf16, at as u32);
        match complete(&a, &k, Encoding::Utf16, pos) {
            CompletionResponse::Array(items) => items,
            CompletionResponse::List(l) => l.items,
        }
        .into_iter()
        .map(|i| i.label)
        .collect()
    }

    /// Oracle finding T1 and T3: after a complete object, and after a
    /// TriG graph name before its `{`, no term or keyword can come (only
    /// `,`, `;`, `.`, `~`, `{|`, or the `{`): nothing is offered.
    #[test]
    fn nothing_is_offered_where_only_punctuation_can_come() {
        let head = "@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\nex:Pump a rdfs:Class .\n";
        for (uri, marked) in [
            (
                "file:///w/a.ttl",
                "ex:Pump a rdfs:Class |;\n  rdfs:label \"p\" .",
            ),
            ("file:///w/a.ttl", "ex:Pump rdfs:label \"pump\"|@en ."),
            ("file:///w/a.ttl", "ex:Pump ex:parts ( ex:a ex:b ) |."),
            (
                "file:///w/a.ttl",
                "<< ex:Pump ex:feeds ex:Hose |>> ex:since 2020 .",
            ),
            ("file:///w/a.trig", "GRAPH ex:h |{ ex:Hose ex:p ex:o . }"),
        ] {
            let labels = labels_in(uri, &format!("{head}{marked}"));
            assert!(labels.is_empty(), "{marked}: {labels:?}");
        }
        // Where a term can come, still offered: a predicate after `;`, an
        // object after the predicate, a graph name after `GRAPH`.
        for (uri, marked, label) in [
            ("file:///w/a.ttl", "ex:Pump a rdfs:Class ; |", "a"),
            ("file:///w/a.ttl", "ex:Pump rdfs:label |", "true"),
            ("file:///w/a.trig", "GRAPH |", "ex:"),
        ] {
            let labels = labels_in(uri, &format!("{head}{marked}"));
            assert!(labels.iter().any(|l| l == label), "{marked}: {labels:?}");
        }
    }

    /// Stories 27 to 32: the slot at the cursor is read from the statement
    /// that holds it, whatever is or is not resolved in it. Each row: the
    /// document, the labels that prove the slot, those it must not offer.
    #[test]
    fn the_slot_follows_the_statement() {
        let ex = "@prefix ex: <http://example.org/> .\n";
        let xsd = "@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";
        let ttl = "file:///w/doc.ttl";
        let trig = "file:///w/doc.trig";
        let subject: &[&str] = &["@prefix", "PREFIX"];
        let rows: &[(&str, String, &[&str], &[&str])] = &[
            // S8-1: after a SPARQL-style directive line, a subject.
            (
                ttl,
                "PREFIX ex: <http://example.org/>\n|".into(),
                subject,
                &["a", "true"],
            ),
            (
                ttl,
                "PREFIX ex: <http://example.org/>\nPRE|".into(),
                &["PREFIX"],
                &[],
            ),
            (
                ttl,
                "BASE <http://example.org/>\n|".into(),
                subject,
                &["a", "true"],
            ),
            (ttl, "VERSION \"1.2\"\n|".into(), subject, &["a", "true"]),
            // S8-5: later items of a collection, and the object after a
            // predicate whose prefix is not declared, are objects.
            (
                ttl,
                format!("{ex}ex:a ex:hasPart ( ex:item1 |"),
                &["true"],
                &["a"],
            ),
            (
                ttl,
                format!("{ex}ex:a ex:hasPart ( ex:item1 ex:item2 |"),
                &["true"],
                &["a"],
            ),
            (ttl, format!("{ex}ex:a nope:knows |"), &["true"], &["a"]),
            // B5: inside `<< … >>` subject, predicate, object; after `>>` a
            // predicate.
            (
                ttl,
                format!("{ex}<< ex:a ex:b ex:c >> |"),
                &["a"],
                &["true"],
            ),
            (ttl, format!("{ex}<< ex:a |"), &["a"], &["true"]),
            (ttl, format!("{ex}<< ex:a ex:b |"), &["true"], &["a"]),
            (
                ttl,
                format!("{ex}ex:s ex:p << ex:a ex:b |"),
                &["true"],
                &["a"],
            ),
            (
                ttl,
                format!("{ex}ex:s ex:p << ex:a ex:b ex:c >> ; |"),
                &["a"],
                &["true"],
            ),
            // T2-18: the first term in a graph block is a subject, with no
            // directive.
            (
                trig,
                format!("{ex}ex:g {{ |"),
                &[],
                &["@prefix", "PREFIX", "@base", "BASE", "a", "true"],
            ),
            (
                trig,
                format!("{ex}ex:g {{ ex:a ex:b ex:c . |"),
                &[],
                &["@prefix", "PREFIX", "a", "true"],
            ),
            (
                trig,
                format!("{ex}ex:g {{ ex:a ex:b ex:c . }}\n|"),
                subject,
                &["a", "true"],
            ),
            // T2-03: after `^^` a datatype, never a boolean.
            (
                ttl,
                format!("{ex}{xsd}ex:s ex:p \"x\"^^|"),
                &[],
                &["true", "false", "a"],
            ),
        ];
        let mut wrong = Vec::new();
        for (uri, marked, want, not) in rows {
            let labels = labels_in(uri, marked);
            let has = |w: &&&str| labels.iter().any(|l| l == **w);
            let missing: Vec<_> = want.iter().filter(|w| !has(w)).collect();
            let offered: Vec<_> = not.iter().filter(has).collect();
            if !missing.is_empty() || !offered.is_empty() {
                wrong.push(format!(
                    "{marked:?}: missing {missing:?}, offered {offered:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Neon review: the reifier after `~` is optional. What may come
    /// instead (`;`, `,`, `{|`, a closing bracket) ends the wait for it,
    /// and a reifier is an IRI or a blank node, never a boolean.
    #[test]
    fn a_reifier_is_optional() {
        let ex = "@prefix ex: <http://example.org/> .\n";
        let ttl = "file:///w/doc.ttl";
        let rows: &[(String, &[&str], &[&str])] = &[
            (format!("{ex}ex:s ex:p ex:o ~ {{| ‸ |}}"), &["a"], &["true"]),
            (
                format!("{ex}ex:s ex:p ex:o ~ {{| ex:q ‸ |}}"),
                &["true"],
                &["a"],
            ),
            (format!("{ex}ex:s ex:p ex:o ~ ; ‸"), &["a"], &["true"]),
            (format!("{ex}ex:s ex:p ex:o ~ , ‸"), &["true"], &["a"]),
            (
                format!("{ex}<< ex:a ex:b ex:c ~ >> ‸"),
                &["a"],
                &["true", "@prefix"],
            ),
            (
                format!("{ex}ex:s ex:p ex:o ~ ‸"),
                &["ex:"],
                &["true", "false", "a", "@prefix"],
            ),
            (format!("{ex}[ ex:q ex:o ~ ] ex:p ‸"), &["true"], &["a"]),
        ];
        let mut wrong = Vec::new();
        for (marked, want, not) in rows {
            let labels = labels_in(ttl, marked);
            let has = |w: &&&str| labels.iter().any(|l| l == **w);
            let missing: Vec<_> = want.iter().filter(|w| !has(w)).collect();
            let offered: Vec<_> = not.iter().filter(has).collect();
            if !missing.is_empty() || !offered.is_empty() {
                wrong.push(format!(
                    "{marked:?}: missing {missing:?}, offered {offered:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // Past an object closed with its reifier left out, nothing.
        for marked in [
            format!("{ex}ex:s ex:p [ ex:q ex:o ~ ] ‸"),
            format!("{ex}ex:s ex:p ex:o {{| ex:q ex:r ~ |}} ‸"),
            format!("{ex}ex:s ex:p ex:o ~ [] ‸"),
        ] {
            assert_eq!(labels_in(ttl, &marked), Vec::<String>::new(), "{marked}");
        }
        // The reader refuses a boolean as a reifier.
        let a = Analysis::new(
            ttl.into(),
            &format!("{ex}ex:s ex:p ex:o ~ true ."),
            Arc::default(),
            true,
        );
        assert!(!a.parsed.errors.is_empty());
    }

    /// Neon review: whether another file uses the term being typed is one
    /// look, not a sorted list of every file that does. Five thousand
    /// files that use it cost what ten do.
    #[test]
    fn timing_the_typed_term_costs_no_more_with_more_files_using_it() {
        let text = "@prefix ex: <http://example.org/> .\nex:a ex:b ex:Used";
        let a = Analysis::new("file:///w/doc.ttl".into(), text, Arc::default(), true);
        let cost = |n: usize| {
            let mut k = Knowledge::default();
            for i in 0..n {
                let uri = format!("file:///w/u{i}.ttl");
                let t = "@prefix ex: <http://example.org/> .\nex:s ex:p ex:Used .\n";
                k.set(
                    &uri,
                    Source::Disk,
                    Arc::new(Analysis::new(uri.clone(), t, Arc::default(), true)),
                );
            }
            let at = text.len() as u32;
            assert_eq!(typed_term(&a, &k, at), None);
            (0..5)
                .map(|_| {
                    let t = std::time::Instant::now();
                    for _ in 0..200 {
                        std::hint::black_box(typed_term(&a, &k, at));
                    }
                    t.elapsed()
                })
                .min()
                .expect("five rounds")
        };
        let (few, many) = (cost(10), cost(5000));
        assert!(many < few * 5, "10 files {few:?}, 5000 files {many:?}");
    }

    /// The slot is read from the statement that holds the cursor: twice
    /// the objects in it cost about twice the work, not more. Counted, not
    /// timed: one walk takes well under a millisecond, which a shared CI
    /// runner cannot time apart from its own pauses.
    #[test]
    fn completion_at_the_end_of_a_long_statement_reads_it_in_linear_work() {
        let work = |n: usize| {
            let objects: Vec<String> = (0..n).map(|i| format!("ex:o{i}")).collect();
            let text = format!(
                "@prefix ex: <http://example.org/> .\nex:s ex:p {}, ",
                objects.join(", ")
            );
            let a = Arc::new(Analysis::new(
                "file:///w/doc.ttl".into(),
                &text,
                Arc::default(),
                true,
            ));
            let mut k = Knowledge::default();
            k.set("file:///w/doc.ttl", Source::Open, a.clone());
            let pos = a.position(Encoding::Utf16, text.len() as u32);
            WALKED.with(|w| w.set(0));
            let CompletionResponse::List(l) = complete(&a, &k, Encoding::Utf16, pos) else {
                panic!("a list")
            };
            assert!(l.items.iter().any(|i| i.label == "true"));
            WALKED.with(|w| w.get())
        };
        let (one, two) = (work(20_000), work(40_000));
        assert!(one > 0, "the walk is counted");
        assert!(
            two as f64 <= 2.05 * one as f64,
            "20,000 objects: {one} tokens read, 40,000: {two}"
        );
    }

    #[test]
    fn other_strings_get_no_completion() {
        let text = format!("{SHAPES}rdfs:label \"Ali\" .\n");
        assert_eq!(complete_at(&text, "\"Ali"), []);
    }

    /// Stories 24 and 25: on the name of a prefix declaration, prefix
    /// names; after it, the namespace of the well-known prefix of that
    /// name; no item adds a declaration.
    #[test]
    fn a_prefix_declaration_offers_prefix_names_and_no_second_declaration() {
        let head = "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c .\n";
        for (text, needle) in [
            (format!("{head}@prefix fo"), "@prefix fo"),
            (format!("{head}PREFIX fo"), "PREFIX fo"),
            (format!("{head}@prefix foaf:"), "@prefix foaf:"),
            (
                format!("{head}@prefix fo\nex:a ex:b ex:c .\n"),
                "@prefix fo",
            ),
        ] {
            let items = items_at(&text, needle);
            let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"foaf:"), "{needle}: {labels:?}");
            for i in &items {
                assert!(i.additional_text_edits.is_none(), "{needle}: {i:?}");
                assert!(i.label.ends_with(':'), "{needle}: {labels:?}");
            }
        }
        for text in [
            format!("{head}@prefix foaf: "),
            format!("{head}PREFIX foaf: "),
        ] {
            let items = items_at(&text, "foaf: ");
            let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(labels, ["<http://xmlns.com/foaf/0.1/>"], "{text:?}");
            assert!(items[0].additional_text_edits.is_none());
        }
        // After the namespace, and in a base, nothing.
        for (text, needle) in [
            (
                format!("{head}@prefix foaf: <http://xmlns.com/foaf/0.1/> "),
                "0.1/> ",
            ),
            (format!("{head}@base <http://example.org/> "), "org/> "),
        ] {
            assert_eq!(items_at(&text, needle), [], "{text:?}");
        }
        // The keyword itself still completes, and the line after a
        // `PREFIX` line is a statement.
        let labels = |text: &str, needle: &str| -> Vec<String> {
            items_at(text, needle)
                .into_iter()
                .map(|i| i.label)
                .collect()
        };
        assert!(labels(&format!("{head}@pre"), "@pre").contains(&"@prefix".to_string()));
        let next = format!("{head}PREFIX foaf: <http://xmlns.com/foaf/0.1/>\nfoaf:Per");
        assert!(labels(&next, "foaf:Per").contains(&"foaf:Person".to_string()));
    }

    /// Neon review: a SPARQL-style directive ends with its operands, not
    /// at the line's end: after them a statement starts on the same line,
    /// and on the next line the namespace may still come.
    #[test]
    fn a_sparql_directive_ends_with_its_operands() {
        let ttl = "file:///w/doc.ttl";
        for marked in [
            "PREFIX ex: <http://example.org/> |",
            "BASE <http://example.org/> |",
            "VERSION \"1.2\" |",
        ] {
            let labels = labels_in(ttl, marked);
            assert!(
                labels.iter().any(|l| l == "@prefix"),
                "{marked}: {labels:?}"
            );
            assert!(!labels.iter().any(|l| l == "a"), "{marked}: {labels:?}");
        }
        let labels = labels_in(ttl, "PREFIX foaf:\n  |");
        assert_eq!(labels, ["<http://xmlns.com/foaf/0.1/>"]);
        // A Turtle directive ends at its `.`.
        let labels = labels_in(ttl, "@prefix ex: <http://example.org/> |");
        assert_eq!(labels, Vec::<String>::new());
    }

    /// Neon review: where the namespace is written already, a second one
    /// is not offered before it.
    #[test]
    fn no_second_namespace_is_offered_before_one() {
        let ttl = "file:///w/doc.ttl";
        for marked in [
            "@prefix rdfs: |<http://www.w3.org/2000/01/rdf-schema#> .",
            "@prefix rdfs: | <http://www.w3.org/2000/01/rdf-schema#> .",
            "PREFIX rdfs: |<http://www.w3.org/2000/01/rdf-schema#>",
            "PREFIX rdfs:\n| # c\n<http://www.w3.org/2000/01/rdf-schema#>",
            "@prefix rdfs: |<http://www.w3.org/2000 .",
        ] {
            assert_eq!(labels_in(ttl, marked), Vec::<String>::new(), "{marked}");
        }
        // Neon re-check: a triple term after it is no namespace.
        for marked in [
            "PREFIX rdfs: |\n<< ex:s ex:p ex:o >> ex:q ex:r .",
            "PREFIX rdfs: |\nex:s ex:p <<( ex:a ex:b ex:c )>> .",
        ] {
            let labels = labels_in(ttl, marked);
            assert_eq!(
                labels,
                ["<http://www.w3.org/2000/01/rdf-schema#>"],
                "{marked}"
            );
        }
    }

    /// Story 26: an `sh:in` value accepted at a string's start replaces the
    /// literal there, its language tag or datatype too; another item is
    /// written before it.
    #[test]
    fn an_enumeration_value_replaces_the_whole_literal() {
        let shape = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                     @prefix ex: <http://example.org/> .\n\
                     ex:S a sh:NodeShape ; sh:targetClass ex:C ;\n\
                     \x20 sh:property [ sh:path ex:p ; sh:in ( \"red\" \"blue\" ) ] .\n";
        for old in ["\"old\"@en", "\"old\"", "\"old\"^^ex:t", "'old' @en"] {
            let text = format!("{shape}ex:s a ex:C ; ex:p {old} .\n");
            let needle = "ex:C ; ex:p ";
            assert_eq!(
                accepted(&text, needle, "\"red\""),
                format!("{shape}ex:s a ex:C ; ex:p \"red\" .\n"),
                "{old}"
            );
            // Another item is written at the cursor.
            let item = items_at(&text, needle)
                .into_iter()
                .find(|i| i.label == "true");
            let Some(CompletionTextEdit::Edit(e)) = item.and_then(|i| i.text_edit) else {
                panic!("{old}: no true")
            };
            assert_eq!(e.range.start, e.range.end, "{old}");
        }
        // A string after white space is not at the cursor: it stays.
        for gap in [" ", "\n"] {
            let text = format!("{shape}ex:s a ex:C ; ex:p {gap}\"old\" .\n");
            assert_eq!(
                accepted(&text, "ex:C ; ex:p ", "\"red\""),
                format!("{shape}ex:s a ex:C ; ex:p \"red\"{gap}\"old\" .\n"),
                "{gap:?}"
            );
        }
        // A literal over two lines cannot be replaced: no item for it.
        let text = format!("{shape}ex:s a ex:C ; ex:p \"\"\"old\nlines\"\"\" .\n");
        let labels: Vec<_> = items_at(&text, "ex:C ; ex:p ")
            .into_iter()
            .map(|i| i.label)
            .collect();
        assert!(!labels.contains(&"\"red\"".to_string()), "{labels:?}");
    }

    /// B6: a workspace term's kind comes from its meta-class, or from
    /// `rdfs:subClassOf`, never from how its type's name ends; a node
    /// shape is offered as a class.
    #[test]
    fn a_term_kind_comes_from_its_meta_class() {
        let text = "@prefix ex: <http://example.org/> .\n\
                    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                    @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    ex:a a ex:BusinessClass .\n\
                    ex:b a ex:RentalProperty .\n\
                    ex:Puppy rdfs:subClassOf ex:Dog .\n\
                    ex:S a sh:NodeShape .\n\
                    ex:z ex:q ex:";
        let a = Arc::new(Analysis::new(
            "file:///w/kinds.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/kinds.ttl", Source::Open, a.clone());
        let pos = a.position(Encoding::Utf16, text.len() as u32);
        let items = match complete(&a, &k, Encoding::Utf16, pos) {
            CompletionResponse::Array(items) => items,
            CompletionResponse::List(l) => l.items,
        };
        let kind = |label: &str| items.iter().find(|i| i.label == label).and_then(|i| i.kind);
        let individual = kind("ex:a");
        assert!(individual.is_some(), "{items:?}");
        assert_eq!(kind("ex:b"), individual);
        assert_eq!(kind("ex:Puppy"), Some(CompletionItemKind::CLASS));
        assert_eq!(kind("ex:S"), Some(CompletionItemKind::CLASS));
    }

    /// A deterministic spread of numbers.
    fn lcg(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed >> 33
    }

    /// The order before: a stable sort of everything by the key computed at
    /// each comparison, then the first [`LIMIT`].
    fn sorted_the_old_way(mut cands: Vec<Candidate>, typed: &str) -> Vec<String> {
        let lower = typed.rsplit(':').next().unwrap_or("").to_lowercase();
        cands.sort_by(|x, y| {
            let px = !local_of(&x.label).to_lowercase().starts_with(&lower);
            let py = !local_of(&y.label).to_lowercase().starts_with(&lower);
            (x.tier, x.rank, px, x.label.len(), &x.label).cmp(&(
                y.tier,
                y.rank,
                py,
                y.label.len(),
                &y.label,
            ))
        });
        cands.truncate(LIMIT);
        cands
            .into_iter()
            .map(|c| format!("{}|{}", c.label, c.detail))
            .collect()
    }

    fn random_candidates(seed: u64, n: usize) -> Vec<Candidate> {
        let mut seed = seed;
        (0..n)
            .map(|i| {
                // Names that tie on length and prefix, duplicates, upper and
                // lower case, and a non-ASCII name now and then.
                let name = match lcg(&mut seed) % 9 {
                    0 => format!("ex:Pé{}", lcg(&mut seed) % 40),
                    1 => format!("ex:P{}", lcg(&mut seed) % 40),
                    2 => format!("ex:p{}", lcg(&mut seed) % 40),
                    3 => format!("ex:q{}", lcg(&mut seed) % 400),
                    _ => format!("ex:p{}", lcg(&mut seed) % 4000),
                };
                Candidate {
                    tier: (lcg(&mut seed) % 4) as u8,
                    rank: (lcg(&mut seed) % 3) as u8,
                    detail: format!("#{i}"),
                    ..Candidate::plain(name, CompletionItemKind::PROPERTY, String::new(), 0)
                }
            })
            .collect()
    }

    /// Sorting computed the lower-cased name of both candidates at every
    /// comparison (31 ms for `ex:p` over 40,000 terms). The order is the same,
    /// ties and duplicate names included, and the cut is as before.
    #[test]
    fn candidates_are_ordered_as_a_full_stable_sort_would() {
        let k = Knowledge::default();
        let prefixes = PrefixMap::default();
        for (seed, n) in [(1, 150), (2, 201), (3, 202), (4, 3000), (5, 20000)] {
            for typed in ["ex:p", "ex:P", "p", "ex:", "ex:pé", ""] {
                let cands = random_candidates(seed, n);
                let expected = sorted_the_old_way(random_candidates(seed, n), typed);
                let mut got = cands;
                let incomplete = finish(
                    &mut got,
                    ranking::Ranking::default(),
                    Slot::Predicate,
                    typed,
                    &k,
                    &prefixes,
                    None,
                );
                let got: Vec<String> = got
                    .into_iter()
                    .map(|c| format!("{}|{}", c.label, c.detail))
                    .collect();
                assert_eq!(got, expected, "seed {seed} n {n} typed {typed:?}");
                assert_eq!(incomplete, n > LIMIT);
            }
        }
    }

    /// `n` described terms `ex:p0`, `ex:p1`, ...: every seventh a class, the
    /// next a property, the others widgets (instances of `ex:Widget`).
    pub(crate) fn knowledge_of_widgets(n: usize) -> Knowledge {
        let mut k = Knowledge::default();
        for f in 0..n.div_ceil(500) {
            let mut t = String::from(
                "@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n",
            );
            for i in f * 500..((f + 1) * 500).min(n) {
                let ty = match i % 7 {
                    0 => "owl:Class",
                    1 => "owl:ObjectProperty",
                    _ => "ex:Widget",
                };
                t.push_str(&format!("ex:p{i} a {ty} ; rdfs:label \"W{i}\" .\n"));
            }
            let uri = format!("file:///w/w{f}.ttl");
            let a = Arc::new(Analysis::new(
                uri.clone(),
                &t,
                Arc::new(PrefixMap::default()),
                true,
            ));
            k.set(&uri, Source::Disk, a);
        }
        k
    }

    /// Building a candidate for each of 40,000 terms to keep 200 of them was
    /// most of the cost. Only the best (and those the ranking moves up) are
    /// built; the items are the ones a full build gives. Written with nested
    /// namespaces, a local name holding `:`, a name that is no PN_PREFIX and
    /// a namespace whose remainder is no PN_LOCAL (the next one writes it).
    #[test]
    fn a_long_list_is_cut_to_what_would_be_shown_anyway() {
        let mut k = knowledge_of_widgets(6000);
        let mut t = String::from("@prefix ex: <http://example.org/> .\n");
        for i in 0..400 {
            t.push_str(&format!(
                "ex:p7:x{i} a ex:Widget .\nex:p3-x{i} a ex:Widget .\n"
            ));
        }
        let a = Arc::new(Analysis::new(
            "file:///w/more.ttl".into(),
            &t,
            Arc::new(PrefixMap::default()),
            true,
        ));
        k.set("file:///w/more.ttl", Source::Disk, a);
        let prefixes: PrefixMap = [
            ("ex", "http://example.org/"),
            ("ex2", "http://example.org/"),
            ("e1", "http://example.org/p1"),
            ("e7", "http://example.org/p7:"),
            ("d3", "http://example.org/p3"),
            ("1x", "http://example.org/p2"),
        ]
        .into_iter()
        .map(|(p, ns)| (p.to_string(), ns.to_string()))
        .collect();
        let ranked = || {
            let mut r = ranking::Ranking::default();
            // Terms far down the plain order, moved up by the ranking.
            for (i, tier) in [
                (5998, ranking::REQUIRED),
                (4001, ranking::SHAPE),
                (3, ranking::SCHEMA),
            ] {
                r.iris.insert(
                    Iri::intern(&format!("http://example.org/p{i}")),
                    ranking::Hit {
                        tier,
                        detail: Some(format!("ranked {i}")),
                        enumerated: false,
                    },
                );
            }
            r
        };
        for slot in [Slot::Predicate, Slot::Object, Slot::Subject, Slot::Class] {
            for typed in ["ex:p", "ex:P1", "ex:p59", "ex:zz", "ex:p7:x", "e7:x1"] {
                let (pfx, local) = typed.split_once(':').unwrap();
                let show = |best: Option<Best>| {
                    let mut cands =
                        prefixed_terms(&k, pfx, local, slot, &prefixes, best, &any).unwrap();
                    let incomplete = finish(&mut cands, ranked(), slot, typed, &k, &prefixes, None);
                    let items: Vec<String> = cands
                        .into_iter()
                        .map(|c| format!("{}|{}|{}|{}", c.label, c.detail, c.tier, c.rank))
                        .collect();
                    (items, incomplete)
                };
                let r = ranked();
                let promoted = |i: Iri| r.iris.contains_key(&i);
                let best = Best {
                    typed,
                    promoted: &promoted,
                };
                assert_eq!(show(Some(best)), show(None), "{slot:?} {typed}");
            }
            // Labelled with an XML entity, as RDF/XML writes them: no colon,
            // so the label is what is compared with what was typed.
            for typed in ["&ex;p", "&ex;P59", "&ex;zz"] {
                let local = &typed[4..];
                let terms = |best: Option<Best>| {
                    let label = |l: &str| format!("&ex;{l}");
                    let mut cands = namespace_terms(
                        &k,
                        "http://example.org/",
                        local,
                        slot,
                        &label,
                        None,
                        best,
                        &any,
                    );
                    let incomplete = finish(&mut cands, ranked(), slot, typed, &k, &prefixes, None);
                    let items: Vec<String> = cands.into_iter().map(|c| c.label).collect();
                    (items, incomplete)
                };
                let r = ranked();
                let promoted = |i: Iri| r.iris.contains_key(&i);
                let best = Best {
                    typed,
                    promoted: &promoted,
                };
                assert_eq!(terms(Some(best)), terms(None), "{slot:?} {typed}");
            }
            // Without a prefix: the resources described, written with the prefixes in scope.
            for typed in ["p", "p1", "P59", "zz", "x1", "x"] {
                let show = |best: Option<Best>| {
                    let mut cands = Vec::new();
                    described_candidates(&mut cands, typed, slot, &k, &prefixes, best);
                    let incomplete = finish(&mut cands, ranked(), slot, typed, &k, &prefixes, None);
                    let items: Vec<String> = cands
                        .into_iter()
                        .map(|c| format!("{}|{}|{}", c.label, c.detail, c.tier))
                        .collect();
                    (items, incomplete)
                };
                let r = ranked();
                let promoted = |i: Iri| r.iris.contains_key(&i);
                let best = Best {
                    typed,
                    promoted: &promoted,
                };
                let (cut, whole) = (show(Some(best)), show(None));
                assert_eq!(cut, whole, "{slot:?} {typed}");
                if typed == "x1" && slot == Slot::Subject {
                    // Each written as `shorten` writes it.
                    let labels: Vec<&str> = whole
                        .0
                        .iter()
                        .map(|i| i.split('|').next().unwrap())
                        .collect();
                    for (label, iri) in [("e7:x1", "p7:x1"), ("ex:p3-x1", "p3-x1")] {
                        assert!(labels.contains(&label), "{label} not in {labels:?}");
                        let iri = format!("http://example.org/{iri}");
                        assert_eq!(shorten(&iri, &prefixes).as_deref(), Some(label));
                    }
                }
            }
        }
    }

    /// Completion of `ex:p` over 40,000 described terms took 31 ms against
    /// 1.3 ms for the same list unfiltered. The work is counted, not timed: the
    /// candidates built are the few that are shown.
    #[test]
    fn typed_completion_over_forty_thousand_terms_builds_few_candidates() {
        let k = knowledge_of_widgets(40_000);
        let prefixes: PrefixMap = [("ex".to_string(), "http://example.org/".to_string())]
            .into_iter()
            .collect();
        let promoted = |_: Iri| false;
        let best = Best {
            typed: "ex:p",
            promoted: &promoted,
        };
        let cands =
            prefixed_terms(&k, "ex", "p", Slot::Predicate, &prefixes, Some(best), &any).unwrap();
        assert!(cands.len() <= LIMIT + 1, "{}", cands.len());
        let mut cands = Vec::new();
        let best = Best {
            typed: "p",
            promoted: &promoted,
        };
        described_candidates(&mut cands, "p", Slot::Subject, &k, &prefixes, Some(best));
        assert!(cands.len() <= LIMIT + 1, "{}", cands.len());
        // And the whole answer is the 200 items.
        let text = "@prefix ex: <http://example.org/> .\n\nex:p";
        let a = Arc::new(Analysis::new(
            "file:///w/doc.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let pos = a.position(Encoding::Utf16, text.len() as u32);
        let CompletionResponse::List(list) = complete(&a, &k, Encoding::Utf16, pos) else {
            panic!("a list")
        };
        assert_eq!(list.items.len(), LIMIT);
        assert!(list.is_incomplete);
    }

    /// The labels completion builds for workspace terms, over `text` at its
    /// `|`, and the number of items.
    pub(crate) fn labels_for(k: &Knowledge, uri: &str, marked: &str) -> (usize, usize) {
        let at = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let a = Analysis::new(uri.into(), &text, Arc::new(PrefixMap::default()), true);
        let pos = a.position(Encoding::Utf16, at as u32);
        let before = labels_built();
        let n = match complete_in(&a, k, Encoding::Utf16, pos, false) {
            CompletionResponse::List(l) => l.items.len(),
            CompletionResponse::Array(items) => items.len(),
        };
        (labels_built() - before, n)
    }

    /// An unqualified name shortened all 40,000 described terms (a label
    /// each) to keep 201. Labels are built for the terms kept: at most
    /// [`LIMIT`] + 1 per list, and those the ranking moves up.
    #[test]
    fn labels_are_built_only_for_the_terms_kept() {
        let k = knowledge_of_widgets(40_000);
        let head = "@prefix ex: <http://example.org/> .\n\n";
        for typed in ["ex:p|", "p|", "ex:p1 ex:p2 p|", "ex:p1 a p|"] {
            let (labels, items) = labels_for(&k, "file:///w/doc.ttl", &format!("{head}{typed}"));
            assert!(labels <= LIMIT + 1, "{typed}: {labels} labels");
            assert_eq!(items, LIMIT, "{typed}");
        }
    }

    /// Story 19: the parse reads the name being typed as a term of the
    /// document; it is no candidate unless something else names it.
    #[test]
    fn the_name_being_typed_is_not_offered() {
        let head = "@prefix ex: <http://example.org/> .\nex:Purchase a ex:Class .\n";
        let labels = |text: &str| -> Vec<String> {
            items_at(text, "ex:p ex:Purch")
                .into_iter()
                .map(|i| i.label)
                .collect()
        };
        let text = format!("{head}ex:s ex:p ex:Purch .\n");
        let got = labels(&text);
        assert!(got.contains(&"ex:Purchase".to_string()), "{got:?}");
        assert!(!got.contains(&"ex:Purch".to_string()), "{got:?}");
        // The short list is still whole: the client filters it.
        let a = Arc::new(Analysis::new(
            "file:///w/doc.ttl".into(),
            &text,
            Arc::default(),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/doc.ttl", Source::Open, a.clone());
        let at = text.find("ex:p ex:Purch").unwrap() + "ex:p ex:Purch".len();
        let pos = a.position(Encoding::Utf16, at as u32);
        let CompletionResponse::List(list) = complete(&a, &k, Encoding::Utf16, pos) else {
            panic!("a list")
        };
        assert!(!list.is_incomplete);
        // Named by another statement too: still a term.
        let got = labels(&format!(
            "{head}ex:Purch a ex:Class .\nex:s ex:p ex:Purch .\n"
        ));
        assert!(got.contains(&"ex:Purch".to_string()), "{got:?}");
    }
}
