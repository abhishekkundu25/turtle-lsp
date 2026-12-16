//! Semantic tokens: IRIs coloured by what they denote.
//!
//! Each IRI is classified once per request, in this order: the types the
//! workspace gives it (owl/rdfs classes, property types, `sh:NodeShape`,
//! datatypes), the well-known datatypes, the vocabulary term kind, what the
//! workspace does with it (used as a predicate ⇒ property, used as a type ⇒
//! class), and last the role it has where it is written (predicate ⇒
//! property, object of `rdf:type` ⇒ class, datatype ⇒ type, else an
//! individual). The prefix part of a prefixed name is a `namespace` token.
//! Literals, numbers and comments are left to the grammar, except the SPARQL
//! queries of SHACL shapes, which get the tokens of a SPARQL document
//! ([`super::embedded`]).

use crate::analysis::{Analysis, Encoding, SemanticFacts};
use crate::knowledge::{Knowledge, TERM_PROPERTY, namespace_of, type_kind};
use crate::syntax::lexer::Kind;
use crate::syntax::{Form, Iri, IriMap, Node, Part, RDF, RDF_TYPE, Ref, Role, Syntax, XSD};
use crate::vocab::{TermKind, VOCABS};
use lsp_types::{
    Range, SemanticToken, SemanticTokenModifier, SemanticTokenType, SemanticTokens,
    SemanticTokensLegend,
};

#[cfg(test)]
thread_local! {
    /// Passes this thread has made over a document's triples for the
    /// semantic facts (the objects of `rdf:type`, the implied kinds).
    static PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn passes() -> usize {
    PASSES.with(|c| c.get())
}

// Token types, as indexes into the legend.
pub(crate) const NAMESPACE: u32 = 0;
pub(crate) const CLASS: u32 = 1;
pub(crate) const PROPERTY: u32 = 2;
pub(crate) const INDIVIDUAL: u32 = 3;
pub(crate) const DATATYPE: u32 = 4;
pub(crate) const KEYWORD: u32 = 5;
/// SPARQL variables and built-in functions, after the RDF types so that
/// their indexes stay put.
pub(crate) const VARIABLE: u32 = 6;
pub(crate) const FUNCTION: u32 = 7;

// Token modifiers, as bits.
pub(crate) const DECLARATION: u32 = 1 << 0;
pub(crate) const DEPRECATED: u32 = 1 << 1;
pub(crate) const DEFAULT_LIBRARY: u32 = 1 << 2;
pub(crate) const UNDESCRIBED: u32 = 1 << 3;

pub(crate) fn legend() -> SemanticTokensLegend {
    SemanticTokensLegend {
        token_types: vec![
            SemanticTokenType::NAMESPACE,
            SemanticTokenType::CLASS,
            SemanticTokenType::PROPERTY,
            SemanticTokenType::ENUM_MEMBER,
            SemanticTokenType::TYPE,
            SemanticTokenType::KEYWORD,
            SemanticTokenType::VARIABLE,
            SemanticTokenType::FUNCTION,
        ],
        token_modifiers: vec![
            SemanticTokenModifier::DECLARATION,
            SemanticTokenModifier::DEPRECATED,
            SemanticTokenModifier::DEFAULT_LIBRARY,
            SemanticTokenModifier::new("undescribed"),
        ],
    }
}

/// Tokens for the whole document.
pub fn full(a: &Analysis, k: &Knowledge, enc: Encoding) -> SemanticTokens {
    encode(a, enc, &raw_tokens(a, k, 0, u32::MAX))
}

/// Tokens that overlap `range`.
pub fn range(a: &Analysis, k: &Knowledge, enc: Encoding, range: Range) -> SemanticTokens {
    let from = a.offset(enc, range.start).unwrap_or(0);
    let to = a.offset(enc, range.end).unwrap_or(u32::MAX).max(from);
    encode(a, enc, &raw_tokens(a, k, from, to))
}

/// One token as a byte span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Raw {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) ty: u32,
    pub(crate) mods: u32,
}

/// What an IRI denotes regardless of where it is written: a token type when
/// one is known, and its modifiers.
#[derive(Clone, Copy)]
pub(crate) struct Class {
    pub(crate) ty: Option<u32>,
    pub(crate) mods: u32,
}

/// Sorted, non-overlapping tokens overlapping `from..to` (a token that only
/// touches `to` is included, so a range ending at a token's start keeps it).
fn raw_tokens(a: &Analysis, k: &Knowledge, from: u32, to: u32) -> Vec<Raw> {
    let p = &a.parsed;
    match p.syntax {
        Syntax::JsonLd => return jsonld_tokens(a, k, from, to),
        // The editor's XML grammar colours RDF/XML and OWL/XML, and the
        // extension's own grammar (or Monaco's) OWL Functional syntax, each
        // read-only.
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => return Vec::new(),
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads => {}
    }
    let wanted = |s: u32, e: u32| e > from && s <= to && s < e;
    let mut out: Vec<Raw> = Vec::new();
    let mut push = |start: u32, end: u32, ty: u32, mods: u32| {
        if wanted(start, end) {
            out.push(Raw {
                start,
                end,
                ty,
                mods,
            });
        }
    };

    // Each list is in text order, its items apart: seek the first that ends
    // after `from`, stop at the first that starts after `to`.
    let tokens = a.tokens();
    let first = tokens.partition_point(|t| t.end <= from);
    for t in tokens[first..].iter().take_while(|t| t.start <= to) {
        if matches!(
            t.kind,
            Kind::PrefixDirective
                | Kind::BaseDirective
                | Kind::VersionDirective
                | Kind::SparqlPrefix
                | Kind::SparqlBase
                | Kind::SparqlVersion
        ) {
            push(t.start, t.end, KEYWORD, 0);
        }
    }
    for d in &p.prefixes {
        push(d.name_span.start, d.name_span.end, NAMESPACE, DECLARATION);
    }
    // Prefixes that resolve to nothing still read as prefixes.
    let uses = &p.prefix_uses;
    let first = uses.partition_point(|u| u.span.end <= from);
    for u in uses[first..]
        .iter()
        .take_while(|u| u.span.start <= to)
        .filter(|u| !u.resolved)
    {
        let name_end = u.span.start + u.name.len() as u32;
        push(u.span.start, name_end.min(u.span.end), NAMESPACE, 0);
    }

    let SemanticFacts {
        type_objects,
        implied,
    } = a.semantic_facts(facts);

    let mut classes: IriMap<Class> = IriMap::default();
    let refs = &p.refs;
    let first = refs.partition_point(|r| r.span.end <= from);
    // The `rdf:type` of a quoted triple: its object is a class, as the
    // object of an outer `rdf:type` is ([`SemanticFacts::type_objects`]).
    let rdf_type = Iri::get(RDF_TYPE);
    let quoted_type = |r: &Ref| r.role == Role::Quoted(Part::Predicate) && Some(r.iri) == rdf_type;
    let mut after_type = first > 0 && quoted_type(&refs[first - 1]);
    for r in refs[first..].iter().take_while(|r| r.span.start <= to) {
        let typed = std::mem::replace(&mut after_type, quoted_type(r));
        let (start, end) = (r.span.start, r.span.end);
        let local_start = match r.form {
            Form::A => {
                push(start, end, KEYWORD, 0);
                continue;
            }
            Form::PName { prefix_len } => {
                push(start, start + prefix_len, NAMESPACE, 0);
                start + prefix_len + 1
            }
            Form::Iri => start,
            // The text at an anchor is not the name (never in a highlighted
            // syntax: RDF/XML has no semantic tokens).
            Form::Anchor => continue,
        };
        let c = *classes
            .entry(r.iri)
            .or_insert_with(|| classify(k, r.iri.as_str()));
        let ty =
            c.ty.or_else(|| implied.get(&r.iri).copied())
                .unwrap_or(match r.role {
                    Role::Predicate | Role::Quoted(Part::Predicate) => PROPERTY,
                    Role::Datatype | Role::Quoted(Part::Datatype) => DATATYPE,
                    _ if type_objects.binary_search(&start).is_ok() => CLASS,
                    Role::Quoted(Part::Object) if typed => CLASS,
                    _ => INDIVIDUAL,
                });
        let decl = if r.role == Role::Subject {
            DECLARATION
        } else {
            0
        };
        push(local_start, end, ty, c.mods | decl);
    }
    super::embedded::semantic_tokens(a, k, from, to, &mut out);

    sort_and_dedupe(&mut out);
    out
}

/// JSON-LD tokens from the source index: keywords and aliases are keywords,
/// keys that expand to an IRI are properties, `@type` values are classes,
/// or in a value object datatypes, and term definitions in this document
/// are declarations.
fn jsonld_tokens(a: &Analysis, k: &Knowledge, from: u32, to: u32) -> Vec<Raw> {
    use crate::jsonld::source::{Origin, UseKind, UseRole};
    let idx = &a.source_index;
    let wanted = |s: u32, e: u32| e > from && s <= to && s < e;
    let mut classes: rustc_hash::FxHashMap<std::sync::Arc<str>, Class> = Default::default();
    let mut classify_iri = |iri: &std::sync::Arc<str>| {
        *classes
            .entry(iri.clone())
            .or_insert_with(|| classify(k, iri))
    };
    let mut out: Vec<Raw> = Vec::new();
    let mut push = |start: u32, end: u32, ty: u32, mods: u32| {
        if wanted(start, end) {
            out.push(Raw {
                start,
                end,
                ty,
                mods,
            });
        }
    };
    // The datatypes of value objects, which the parse records.
    let refs = &a.parsed.refs;
    let datatype_at = |start: u32| {
        let i = refs.partition_point(|r| r.span.start < start);
        refs[i..]
            .iter()
            .take_while(|r| r.span.start == start)
            .any(|r| r.role == Role::Datatype)
    };
    let first = idx.uses.partition_point(|u| u.span.end <= from);
    for u in idx.uses[first..].iter().take_while(|u| u.span.start <= to) {
        let (start, end) = (u.span.start, u.span.end);
        match u.kind {
            UseKind::Keyword | UseKind::Alias { .. } => push(start, end, KEYWORD, 0),
            _ => {
                let Some(iri) = &u.iri else { continue };
                let c = classify_iri(iri);
                match u.role {
                    // A value object's `@type` is a datatype, as its IRI is
                    // known; a node's is a class.
                    UseRole::Type if datatype_at(start) => {
                        push(start, end, c.ty.unwrap_or(DATATYPE), c.mods)
                    }
                    UseRole::Type => push(start, end, CLASS, c.mods),
                    UseRole::Key => push(start, end, PROPERTY, c.mods),
                    UseRole::Id => {}
                }
            }
        }
    }
    for d in idx
        .definitions
        .iter()
        .filter(|d| d.origin == Origin::Document)
    {
        let Some(iri) = &d.iri else { continue };
        if crate::jsonld::context::is_keyword(iri) {
            push(d.key.start, d.key.end, KEYWORD, DECLARATION);
        } else if !iri.starts_with("_:") {
            let c = classify_iri(iri);
            push(d.key.start, d.key.end, PROPERTY, c.mods | DECLARATION);
        }
    }
    sort_and_dedupe(&mut out);
    out
}

/// Sorts tokens by start and drops any that overlaps the one before it
/// (overlaps only come from damaged text; the first token is kept).
pub(crate) fn sort_and_dedupe(out: &mut Vec<Raw>) {
    if !out.is_sorted_by_key(|t| t.start) {
        out.sort_by_key(|t| t.start);
    }
    let mut end = 0;
    out.retain(|t| {
        let keep = t.start >= end;
        if keep {
            end = t.end;
        }
        keep
    });
}

/// Schema links that say what their subject / object is, e.g. both ends of
/// `rdfs:subClassOf` are classes and the subject of `rdfs:domain` is a property.
const SCHEMA_LINKS: &[(&str, Option<u32>, Option<u32>)] = &[
    (
        "http://www.w3.org/2000/01/rdf-schema#subClassOf",
        Some(CLASS),
        Some(CLASS),
    ),
    (
        "http://www.w3.org/2002/07/owl#equivalentClass",
        Some(CLASS),
        Some(CLASS),
    ),
    (
        "http://www.w3.org/2002/07/owl#disjointWith",
        Some(CLASS),
        Some(CLASS),
    ),
    (
        "http://www.w3.org/2000/01/rdf-schema#subPropertyOf",
        Some(PROPERTY),
        Some(PROPERTY),
    ),
    (
        "http://www.w3.org/2002/07/owl#equivalentProperty",
        Some(PROPERTY),
        Some(PROPERTY),
    ),
    (
        "http://www.w3.org/2002/07/owl#inverseOf",
        Some(PROPERTY),
        Some(PROPERTY),
    ),
    (
        "http://www.w3.org/2000/01/rdf-schema#domain",
        Some(PROPERTY),
        Some(CLASS),
    ),
    (
        "http://www.w3.org/2000/01/rdf-schema#range",
        Some(PROPERTY),
        Some(CLASS),
    ),
    (
        "http://www.w3.org/2002/07/owl#onProperty",
        None,
        Some(PROPERTY),
    ),
    ("http://www.w3.org/ns/shacl#targetClass", None, Some(CLASS)),
    ("http://www.w3.org/ns/shacl#class", None, Some(CLASS)),
    ("http://www.w3.org/ns/shacl#path", None, Some(PROPERTY)),
];

/// The facts of the whole document, in one pass over its triples: the
/// objects of `rdf:type`, and the term kinds its schema links imply (first
/// link wins).
fn facts(p: &crate::syntax::Parsed) -> SemanticFacts {
    #[cfg(test)]
    PASSES.with(|c| c.set(c.get() + 1));
    let rdf_type = Iri::get(RDF_TYPE);
    let links: Vec<(Iri, Option<u32>, Option<u32>)> = SCHEMA_LINKS
        .iter()
        .filter_map(|&(iri, s, o)| Some((Iri::get(iri)?, s, o)))
        .collect();
    let mut type_objects = Vec::new();
    let mut implied = IriMap::default();
    for t in &p.triples {
        if Some(t.p) == rdf_type {
            if matches!(t.o, Node::Iri(_)) {
                type_objects.push(t.o_span.start);
            }
            continue;
        }
        let Some(&(_, s, o)) = links.iter().find(|l| l.0 == t.p) else {
            continue;
        };
        if let (Node::Iri(i), Some(kind)) = (&t.s, s) {
            implied.entry(*i).or_insert(kind);
        }
        if let (Node::Iri(i), Some(kind)) = (&t.o, o) {
            implied.entry(*i).or_insert(kind);
        }
    }
    type_objects.sort_unstable();
    type_objects.dedup();
    type_objects.shrink_to_fit();
    SemanticFacts {
        type_objects,
        implied,
    }
}

const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const SH_NODE_SHAPE: &str = "http://www.w3.org/ns/shacl#NodeShape";

/// The type an `rdf:type` value gives its subject, for the types that say
/// what kind of term it is.
fn meta_type(t: Iri) -> Option<u32> {
    if let Some(local) = t.strip_prefix(OWL) {
        return match local {
            "Class" | "Restriction" => Some(CLASS),
            "NamedIndividual" => Some(INDIVIDUAL),
            _ if type_kind(t) & TERM_PROPERTY != 0 => Some(PROPERTY),
            _ => None,
        };
    }
    match t {
        _ if t == SH_NODE_SHAPE => Some(CLASS),
        _ if t.strip_prefix(RDFS) == Some("Class") => Some(CLASS),
        _ if t.strip_prefix(RDFS) == Some("Datatype") => Some(DATATYPE),
        _ if t.strip_prefix(RDF) == Some("Property") => Some(PROPERTY),
        _ => None,
    }
}

/// Built-in datatypes: XSD's, rdf's literal types, rdfs:Literal, and the two
/// the OWL 2 datatype map adds, owl:real and owl:rational.
fn is_datatype(iri: &str) -> bool {
    if let Some(local) = iri.strip_prefix(XSD) {
        return local.chars().next().is_some_and(char::is_alphabetic)
            && VOCABS
                .lookup(iri)
                .and_then(|(v, l)| v.term(l))
                .is_none_or(|t| t.kind == TermKind::Class);
    }
    matches!(
        iri.strip_prefix(RDF),
        Some("langString" | "dirLangString" | "HTML" | "XMLLiteral" | "JSON" | "PlainLiteral")
    ) || iri.strip_prefix(RDFS) == Some("Literal")
        || matches!(iri.strip_prefix(OWL), Some("real" | "rational"))
}

/// What `iri` denotes, from the workspace and the vocabularies.
pub(crate) fn classify(k: &Knowledge, iri: &str) -> Class {
    let term = VOCABS.lookup(iri);
    let vocab_term = term.and_then(|(v, local)| v.term(local));
    let mut mods = 0;
    if term.is_some() {
        mods |= DEFAULT_LIBRARY;
    }
    if vocab_term.is_some_and(|t| t.deprecated) || k.deprecated_here(iri) {
        mods |= DEPRECATED;
    }
    if k.is_own_namespace(namespace_of(iri)) && !k.is_described(iri) {
        mods |= UNDESCRIBED;
    }
    let ty = k
        .types(iri)
        .iter()
        .find_map(|t| meta_type(*t))
        .or_else(|| is_datatype(iri).then_some(DATATYPE))
        .or_else(|| {
            vocab_term.map(|t| match t.kind {
                TermKind::Class if t.datatype => DATATYPE,
                TermKind::Class => CLASS,
                TermKind::Property => PROPERTY,
                TermKind::Individual => INDIVIDUAL,
            })
        })
        .or_else(|| k.used_as_predicate(iri).then_some(PROPERTY))
        .or_else(|| (!k.instances(iri).is_empty()).then_some(CLASS));
    Class { ty, mods }
}

/// Width of `s` in the client's position encoding.
fn width(enc: Encoding, s: &str) -> u32 {
    match enc {
        Encoding::Utf8 => s.len() as u32,
        Encoding::Utf16 if s.is_ascii() => s.len() as u32,
        Encoding::Utf16 => s.chars().map(|c| c.len_utf16() as u32).sum(),
    }
}

/// Relative LSP encoding. Tokens never span lines (IRIs and prefixed names
/// cannot contain line breaks).
fn encode(a: &Analysis, enc: Encoding, raw: &[Raw]) -> SemanticTokens {
    encode_with(&a.text, enc, raw, |o| a.position(enc, o))
}

/// [`encode`] for any document: `position` maps a byte offset of `text`.
pub(crate) fn encode_with(
    text: &str,
    enc: Encoding,
    raw: &[Raw],
    position: impl Fn(u32) -> lsp_types::Position,
) -> SemanticTokens {
    let mut data = Vec::with_capacity(raw.len());
    let (mut line, mut col) = (0, 0);
    for t in raw {
        let s = &text[t.start as usize..t.end as usize];
        if s.contains(['\n', '\r']) {
            continue;
        }
        let p = position(t.start);
        let delta_start = if p.line == line {
            p.character - col
        } else {
            p.character
        };
        data.push(SemanticToken {
            delta_line: p.line - line,
            delta_start,
            length: width(enc, s),
            token_type: t.ty,
            token_modifiers_bitset: t.mods,
        });
        (line, col) = (p.line, p.character);
    }
    SemanticTokens {
        result_id: None,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::Source;
    use crate::syntax::PrefixMap;
    use std::sync::Arc;

    fn tokens(text: &str, enc: Encoding) -> Vec<(String, u32, u32)> {
        tokens_of(
            Analysis::new(
                "file:///t.ttl".into(),
                text,
                Arc::new(PrefixMap::default()),
                true,
            ),
            enc,
        )
    }

    /// B2/T4/b2-T4-5: the tokens of a one-token range on a subject with N
    /// direct types take time linear in N: twice the types, at most 2.2
    /// times the time plus 5 ms, best of three.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_a_one_token_range_is_linear_in_the_subjects_types() {
        let time = |n: usize| {
            let types: Vec<String> = (0..n).map(|i| format!("ex:T{i}")).collect();
            let text = format!(
                "@prefix ex: <http://example.org/> .\nex:s a {} .\n",
                types.join(", ")
            );
            let a = Arc::new(Analysis::new(
                "file:///t.ttl".into(),
                &text,
                Arc::default(),
                true,
            ));
            let mut k = Knowledge::default();
            k.set("file:///t.ttl", Source::Open, a.clone());
            let token = Range::new(
                lsp_types::Position::new(1, 0),
                lsp_types::Position::new(1, 4),
            );
            let run = || {
                let start = std::time::Instant::now();
                let tokens = range(&a, &k, Encoding::Utf16, token);
                assert!(!tokens.data.is_empty());
                start.elapsed().as_secs_f64()
            };
            (0..3).map(|_| run()).fold(f64::INFINITY, f64::min)
        };
        let (small, big) = (time(20_000), time(40_000));
        assert!(
            big <= 2.2 * small + 0.005,
            "20,000 types: {small:.4}s, 40,000: {big:.4}s"
        );
    }

    /// No token is made at a reference whose text is not at its span
    /// ([`Form::Anchor`]); the lexed tokens around it stay.
    #[test]
    fn an_anchored_reference_gets_no_token() {
        let text =
            "@prefix ex: <http://example.org/> .\nex:s ex:p <http://example.org/o>, \"x\" .\n";
        let words = |a: Analysis| -> Vec<String> {
            tokens_of(a, Encoding::Utf8)
                .into_iter()
                .map(|(s, _, _)| s)
                .collect()
        };
        let names = ["s", "p", "<http://example.org/o>"];
        let written = words(Analysis::new(
            "file:///t.ttl".into(),
            text,
            Arc::default(),
            true,
        ));
        assert!(
            names.iter().all(|n| written.contains(&n.to_string())),
            "{written:?}"
        );
        let anchored = words(Analysis::anchored("file:///t.ttl", text, Syntax::Turtle));
        assert!(
            names.iter().all(|n| !anchored.contains(&n.to_string())),
            "{anchored:?}"
        );
    }

    fn tokens_of(a: Analysis, enc: Encoding) -> Vec<(String, u32, u32)> {
        let a = Arc::new(a);
        let text = a.text.to_string();
        let text = text.as_str();
        let mut k = Knowledge::default();
        k.set("file:///t.ttl", Source::Open, a.clone());
        // Decode back to (text, type, modifiers) via absolute positions.
        let lines: Vec<&str> = text.split('\n').collect();
        let (mut line, mut col) = (0u32, 0u32);
        full(&a, &k, enc)
            .data
            .iter()
            .map(|t| {
                if t.delta_line > 0 {
                    col = 0;
                }
                line += t.delta_line;
                col += t.delta_start;
                let l = lines[line as usize];
                let s: String = match enc {
                    Encoding::Utf8 => l[col as usize..(col + t.length) as usize].to_string(),
                    Encoding::Utf16 => {
                        let u: Vec<u16> = l.encode_utf16().collect();
                        String::from_utf16(&u[col as usize..(col + t.length) as usize]).unwrap()
                    }
                };
                (s, t.token_type, t.token_modifiers_bitset)
            })
            .collect()
    }

    #[test]
    fn classifies_terms_by_knowledge_vocabulary_and_role() {
        let text = "@prefix ex: <http://example.com/ns#> .\n\
                    PREFIX owl: <http://www.w3.org/2002/07/owl#>\n\
                    ex:Pump a owl:Class .\n\
                    ex:p1 a ex:Pump ; ex:pressure \"1\"^^<http://www.w3.org/2001/XMLSchema#int> .\n\
                    ex:pressure ex:note ex:p1 .\n\
                    ex:Big <http://www.w3.org/2000/01/rdf-schema#subClassOf> ex:Thing .\n\
                    ex:note ex:pressure \"n\" .\n";
        let t = tokens(text, Encoding::Utf16);
        let find = |s: &str| {
            t.iter()
                .filter(|x| x.0 == s)
                .map(|x| (x.1, x.2))
                .collect::<Vec<_>>()
        };
        assert_eq!(find("@prefix"), [(KEYWORD, 0)]);
        assert_eq!(find("PREFIX"), [(KEYWORD, 0)]);
        assert_eq!(find("a"), [(KEYWORD, 0), (KEYWORD, 0)]);
        assert_eq!(find("ex")[0], (NAMESPACE, DECLARATION));
        assert_eq!(find("ex")[1], (NAMESPACE, 0));
        // Declared owl:Class: a class everywhere, a declaration as subject.
        assert_eq!(find("Pump"), [(CLASS, DECLARATION), (CLASS, 0)]);
        assert_eq!(find("Class"), [(CLASS, DEFAULT_LIBRARY)]);
        // Used as a predicate somewhere: a property, even as subject.
        assert_eq!(
            find("pressure"),
            [(PROPERTY, 0), (PROPERTY, DECLARATION), (PROPERTY, 0)]
        );
        assert_eq!(find("p1"), [(INDIVIDUAL, DECLARATION), (INDIVIDUAL, 0)]);
        // Both ends of rdfs:subClassOf are classes, even undeclared ones.
        assert_eq!(find("Big"), [(CLASS, DECLARATION)]);
        assert_eq!(find("Thing"), [(CLASS, UNDESCRIBED)]);
        assert_eq!(
            find("<http://www.w3.org/2001/XMLSchema#int>"),
            [(DATATYPE, DEFAULT_LIBRARY)]
        );
    }

    /// b2-T4-9: a term inside `<< >>` or `<<( )>>` is coloured by its place
    /// in the quoted triple, as outside it.
    #[test]
    fn terms_in_a_quoted_triple_keep_their_colour() {
        let text = "@prefix ex: <http://example.com/ns#> .\n\
                    << ex:s ex:qp \"1\"^^ex:dt >> ex:q ex:o .\n\
                    ex:t ex:holds <<( ex:s2 ex:qp2 \"2\"^^ex:dt2 )>> .\n\
                    ex:u ex:holds <<( ex:s3 a ex:K )>> .\n";
        let t = tokens(text, Encoding::Utf16);
        let ty = |s: &str| t.iter().find(|x| x.0 == s).map(|x| x.1);
        for (local, want) in [
            ("qp", PROPERTY),
            ("dt", DATATYPE),
            ("qp2", PROPERTY),
            ("dt2", DATATYPE),
            ("K", CLASS),
            ("s", INDIVIDUAL),
            ("s3", INDIVIDUAL),
        ] {
            assert_eq!(ty(local), Some(want), "{local}");
        }
    }

    /// b1-S1-2: the `@type` of a JSON-LD value object is a datatype.
    #[test]
    fn the_type_of_a_jsonld_value_object_is_a_datatype() {
        let text = r#"{"@context": {"ex": "http://example.com/ns#", "xsd": "http://www.w3.org/2001/XMLSchema#"},
"@id": "ex:s", "@type": "ex:Thing", "ex:p": {"@value": "1", "@type": "xsd:integer"}}"#;
        let a = Analysis::with_syntax(
            "file:///t.jsonld".into(),
            text,
            Arc::default(),
            true,
            Syntax::JsonLd,
        );
        let t = tokens_of(a, Encoding::Utf16);
        let ty = |s: &str| t.iter().find(|x| x.0 == s).map(|x| x.1);
        assert_eq!(ty("xsd:integer"), Some(DATATYPE), "{t:?}");
        assert_eq!(ty("ex:Thing"), Some(CLASS), "{t:?}");
    }

    /// A vocabulary datatype that is a class (`geo:wktLiteral`) and an
    /// unknown IRI are datatypes in a value object's `@type`; a node's
    /// `@type` is a class even when its IRI is a predicate too. In Turtle
    /// the vocabulary datatype is a datatype too.
    #[test]
    fn a_jsonld_type_is_a_datatype_in_a_value_and_a_class_in_a_node() {
        let text = r#"{"@context": {"ex": "http://example.com/ns#", "geo": "http://www.opengis.net/ont/geosparql#"},
"@id": "ex:s", "@type": "ex:p", "ex:p": [{"@value": "POINT(1 2)", "@type": "geo:wktLiteral"}, {"@value": "1", "@type": "ex:myType"}]}"#;
        let a = Analysis::with_syntax(
            "file:///t.jsonld".into(),
            text,
            Arc::default(),
            true,
            Syntax::JsonLd,
        );
        let t = tokens_of(a, Encoding::Utf16);
        let ty = |s: &str| t.iter().find(|x| x.0 == s).map(|x| x.1);
        assert_eq!(ty("geo:wktLiteral"), Some(DATATYPE), "{t:?}");
        assert_eq!(ty("ex:myType"), Some(DATATYPE), "{t:?}");
        let node_type = t.iter().filter(|x| x.0 == "ex:p").map(|x| x.1);
        assert_eq!(node_type.collect::<Vec<_>>(), [CLASS, PROPERTY], "{t:?}");
        let turtle = "@prefix geo: <http://www.opengis.net/ont/geosparql#> .\n\
                      <urn:s> <urn:p> \"POINT(1 2)\"^^geo:wktLiteral .\n";
        let t = tokens(turtle, Encoding::Utf16);
        assert_eq!(
            t.iter().find(|x| x.0 == "wktLiteral").map(|x| x.1),
            Some(DATATYPE),
            "{t:?}"
        );
    }

    #[test]
    fn owl_real_and_rational_are_datatypes() {
        let text = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                    <http://example.org/ns#size> rdfs:range owl:real .\n\
                    <http://example.org/ns#ratio> rdfs:range owl:rational .\n";
        let t = tokens(text, Encoding::Utf16);
        for local in ["real", "rational"] {
            let found: Vec<_> = t
                .iter()
                .filter(|x| x.0 == local)
                .map(|x| (x.1, x.2))
                .collect();
            assert_eq!(found, [(DATATYPE, DEFAULT_LIBRARY)], "owl:{local}");
        }
    }

    #[test]
    fn utf16_and_utf8_columns_and_lengths() {
        let text =
            "@prefix ex: <http://example.com/ns#> .\nex:é😀 ex:p <http://example.com/ns#ü> .\n";
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            let t = tokens(text, enc);
            let names: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
            assert_eq!(
                names,
                [
                    "@prefix",
                    "ex",
                    "ex",
                    "é😀",
                    "ex",
                    "p",
                    "<http://example.com/ns#ü>"
                ],
                "{enc:?}"
            );
        }
    }

    #[test]
    fn deprecated_and_undescribed() {
        let mut text = String::from(
            "@prefix ex: <http://example.com/ns#> .\n@prefix vcard: <http://www.w3.org/2006/vcard/ns#> .\n",
        );
        // Enough described terms for ex: to count as an own namespace (80%).
        for i in 0..8 {
            text.push_str(&format!("ex:t{i} ex:p \"x\" .\n"));
        }
        text.push_str("ex:p ex:p \"x\" .\nex:q ex:p \"x\" .\n");
        text.push_str("ex:t0 a vcard:Email ; ex:q ex:ghost .\n");
        let t = tokens(&text, Encoding::Utf16);
        let get = |s: &str| t.iter().find(|x| x.0 == s).map(|x| (x.1, x.2)).unwrap();
        assert_eq!(get("Email"), (CLASS, DEPRECATED | DEFAULT_LIBRARY));
        assert_eq!(get("ghost"), (INDIVIDUAL, UNDESCRIBED));
        assert_eq!(get("t1"), (INDIVIDUAL, DECLARATION));
    }

    #[test]
    fn own_deprecated_terms_are_struck_through() {
        let v = Arc::new(Analysis::new(
            "file:///v.ttl".into(),
            "<http://example.com/ns#old> <http://www.w3.org/2002/07/owl#deprecated> true .\n",
            Arc::new(PrefixMap::default()),
            false,
        ));
        let text = "@prefix ex: <http://example.com/ns#> .\nex:a ex:p ex:old .\n";
        let a = Arc::new(Analysis::new(
            "file:///t.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///v.ttl", Source::Disk, v);
        k.set("file:///t.ttl", Source::Open, a);
        assert_ne!(
            classify(&k, "http://example.com/ns#old").mods & DEPRECATED,
            0
        );
        assert_eq!(classify(&k, "http://example.com/ns#a").mods & DEPRECATED, 0);
    }

    /// (line, column, text, type) of each token.
    fn placed(text: &str, enc: Encoding) -> Vec<(u32, u32, String, u32)> {
        let a = Arc::new(Analysis::new(
            "file:///t.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///t.ttl", Source::Open, a.clone());
        let lines: Vec<&str> = text.split('\n').collect();
        let (mut line, mut col) = (0u32, 0u32);
        full(&a, &k, enc)
            .data
            .iter()
            .map(|t| {
                if t.delta_line > 0 {
                    col = 0;
                }
                line += t.delta_line;
                col += t.delta_start;
                let s = lines[line as usize][col as usize..(col + t.length) as usize].to_string();
                (line, col, s, t.token_type)
            })
            .collect()
    }

    #[test]
    fn shacl_queries_get_sparql_tokens() {
        let head = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    @prefix ex: <http://example.com/> .\n\
                    ex:P sh:declare [ sh:prefix \"my\" ; sh:namespace \"http://example.com/my#\" ] .\n";
        // An escape before the variable and the prefixed names. `my:` comes
        // from sh:declare; `ex:` is not declared for the queries, so its
        // local names stay plain.
        let one = "ex:S sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { $this ex:p \\\"a\\\" ; my:q ?v }\" ] .\n";
        let three = "ex:T sh:sparql [ sh:prefixes ex:P ; sh:ask \"\"\"\n  ASK {\n    FILTER NOT EXISTS { $this ex:next ?n }\n  }\"\"\" ] .\n";
        let text = format!("{head}{one}{three}");
        let got = placed(&text, Encoding::Utf8);
        let lines: Vec<&str> = text.split('\n').collect();
        // `word` at `skip` bytes into the first `needle` of `line`.
        let at = |line: u32, needle: &str, skip: usize, word: &str| {
            let col = (lines[line as usize].find(needle).unwrap() + skip) as u32;
            (line, col, word.to_string())
        };
        let inside = |l: u32, c: u32| {
            (l == 3 && c > lines[3].find("select").unwrap() as u32)
                || (l == 4 && c > lines[4].find("ask").unwrap() as u32)
                || (5..=7).contains(&l)
        };
        let embedded: Vec<(u32, u32, String, u32)> =
            got.iter().filter(|t| inside(t.0, t.1)).cloned().collect();
        let want: Vec<((u32, u32, String), u32)> = vec![
            (at(3, "SELECT", 0, "SELECT"), KEYWORD),
            (at(3, "$this W", 0, "$this"), VARIABLE),
            (at(3, "WHERE", 0, "WHERE"), KEYWORD),
            (at(3, "$this ex", 0, "$this"), VARIABLE),
            (at(3, "ex:p ", 0, "ex"), NAMESPACE),
            (at(3, "my:q", 0, "my"), NAMESPACE),
            (at(3, "my:q", 3, "q"), PROPERTY),
            (at(3, "?v", 0, "?v"), VARIABLE),
            (at(5, "ASK", 0, "ASK"), KEYWORD),
            (at(6, "FILTER", 0, "FILTER"), KEYWORD),
            (at(6, "NOT", 0, "NOT"), KEYWORD),
            (at(6, "EXISTS", 0, "EXISTS"), KEYWORD),
            (at(6, "$this", 0, "$this"), VARIABLE),
            (at(6, "ex:next", 0, "ex"), NAMESPACE),
            (at(6, "?n", 0, "?n"), VARIABLE),
        ];
        let want: Vec<(u32, u32, String, u32)> = want
            .into_iter()
            .map(|((l, c, s), t)| (l, c, s, t))
            .collect();
        assert_eq!(embedded, want);

        // Everything else is what the document gets without the queries.
        let plain = format!(
            "{head}{}{}",
            one.replace(
                &one[one.find("\"SELECT").unwrap()..one.rfind(" ]").unwrap()],
                "\"q\""
            ),
            "ex:T sh:sparql [ sh:prefixes ex:P ; sh:ask \"\"\"q\"\"\" ] .\n",
        );
        let rest: Vec<_> = got.into_iter().filter(|t| !inside(t.0, t.1)).collect();
        assert_eq!(rest, placed(&plain, Encoding::Utf8));
    }

    #[test]
    fn range_keeps_tokens_overlapping_it_and_tokens_never_overlap() {
        let text = "@prefix ex: <http://example.com/ns#> .\nex:a ex:p ex:b .\nex:c ex:p ex:d .\n";
        let a = Analysis::new(
            "file:///t.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        );
        let k = Knowledge::default();
        let r = Range::new(
            lsp_types::Position::new(1, 6),
            lsp_types::Position::new(1, 8),
        );
        let got = range(&a, &k, Encoding::Utf16, r).data;
        // `ex` and `p` of ex:p.
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].delta_line, got[0].delta_start), (1, 5));
        let raw = raw_tokens(&a, &k, 0, u32::MAX);
        assert!(raw.windows(2).all(|w| w[0].end <= w[1].start));
    }

    /// A schema at the top of a document, its uses at the bottom, a query
    /// literal and an undeclared prefix in between.
    fn schema_then_uses() -> String {
        let mut text = String::from(
            "@prefix ex: <http://example.com/ns#> .\n\
             @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
             ex:C a rdfs:Class .\n\
             ex:p rdfs:domain ex:D ; rdfs:range ex:E .\n",
        );
        for i in 0..100 {
            text.push_str(&format!("ex:s{i} ex:q ex:o{i}, \"label {i}\"@en .\n"));
        }
        for q in 0..3 {
            text.push_str(&format!(
                "ex:S{q} sh:select \"SELECT ?s WHERE {{ ?s ex:p ?o{q} }}\" .\nund:x ex:p ex:y .\n"
            ));
            for i in 0..10 {
                text.push_str(&format!("ex:r{q}x{i} ex:q ex:o .\n"));
            }
        }
        for i in 0..100 {
            text.push_str(&format!("ex:t{i} a ex:C .\n"));
        }
        text.push_str("ex:x ex:p ex:y .\nex:y a ex:D .\nex:z ex:q ex:E .\n");
        text
    }

    /// The tokens of a range are the document's tokens that overlap it:
    /// what the schema at the top says colours the uses at the bottom.
    #[test]
    fn range_tokens_are_the_full_tokens_cut_to_the_range() {
        let text = schema_then_uses();
        let a = Arc::new(Analysis::new(
            "file:///t.ttl".into(),
            &text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///t.ttl", Source::Open, a.clone());
        assert!(
            a.parsed.prefix_uses.is_sorted_by_key(|u| u.span.start),
            "the prefix uses are in text order"
        );
        let all = raw_tokens(&a, &k, 0, u32::MAX);
        // The variables of the three queries.
        assert_eq!(all.iter().filter(|t| t.ty == VARIABLE).count(), 9);
        let cut = |from: u32, to: u32| -> Vec<Raw> {
            all.iter()
                .copied()
                .filter(|t| t.end > from && t.start <= to)
                .collect()
        };
        let len = text.len() as u32;
        let mut windows: Vec<(u32, u32)> = (0..len)
            .step_by(37)
            .flat_map(|from| [0, 1, 40, 400].map(|w| (from, from + w)))
            .collect();
        // Ranges that end at a token's start or start at its end.
        for t in &all {
            windows.extend([(t.start, t.start), (t.end, t.end + 10), (0, t.start)]);
        }
        for (from, to) in windows {
            assert_eq!(raw_tokens(&a, &k, from, to), cut(from, to), "{from}..{to}");
        }
        // The schema's kinds reach the uses at the bottom.
        let at = |s: &str| {
            let o = text.rfind(s).unwrap() as u32 + 3;
            raw_tokens(&a, &k, o, o)[0].ty
        };
        assert_eq!(at("ex:D ."), CLASS);
        assert_eq!(at("ex:E .\n"), CLASS);
    }

    /// Each range request made two passes over the triples, for the
    /// objects of `rdf:type` and the kinds schema links imply (A3-13): they
    /// are the facts of the whole document, made once per analysis.
    #[test]
    fn two_range_requests_make_one_pass_over_the_triples() {
        let text = schema_then_uses();
        let a = Arc::new(Analysis::new(
            "file:///t.ttl".into(),
            &text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///t.ttl", Source::Open, a.clone());
        let bottom = text.lines().count() as u32 - 1;
        let before = passes();
        let (scans, _, indexed) = crate::features::embedded::counts();
        for line in [bottom, bottom - 1] {
            let r = Range::new(
                lsp_types::Position::new(line, 0),
                lsp_types::Position::new(line + 1, 0),
            );
            assert!(!range(&a, &k, Encoding::Utf16, r).data.is_empty());
        }
        assert_eq!(passes() - before, 1);
        // The query literals are found once, and no query is in the range:
        // no subject index for its prefixes.
        let (s, _, i) = crate::features::embedded::counts();
        assert_eq!((s - scans, i - indexed), (1, 0));
    }
}
