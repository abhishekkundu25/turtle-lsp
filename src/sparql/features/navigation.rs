//! Definition, references and highlights in SPARQL documents. The cursor is
//! on a variable (scoped by the structure), a prefix (the prefix part of a
//! prefixed name, or the name of a `PREFIX` line) or a term (an IRI,
//! prefixed name or `a`), as for Turtle in `features::navigation`.

use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::features::navigation::{self as rdf, uri};
use crate::features::prefixes::effective;
use crate::knowledge::Knowledge;
use crate::sparql::{Form, PrefixDecl, PrefixSource, TermRef, VarOcc};
use crate::syntax::Span;
use lsp_types::*;
use std::sync::Arc;

pub(super) enum Target<'a> {
    Var(&'a VarOcc),
    /// A prefix name, at `span` (the name without its colon).
    Prefix {
        name: String,
        span: Span,
        of: PrefixOf<'a>,
    },
    Term(&'a TermRef),
}

/// Where the prefix name under the cursor is written.
pub(super) enum PrefixOf<'a> {
    /// The name a `PREFIX` line declares.
    Line(&'a PrefixDecl),
    /// The prefix part of a prefixed name.
    Name(&'a TermRef),
}

/// What the cursor is on, for every feature that reads one token: a token
/// that starts at the cursor wins over one that ends there, whatever their
/// kinds (`?s<iri>|?o` is on `?o`).
pub(super) fn target_at(q: &SparqlAnalysis, offset: u32) -> Option<Target<'_>> {
    target_where(q, offset, Span::holds).or_else(|| target_where(q, offset, Span::contains))
}

/// The target whose span `hit` takes `offset` in.
fn target_where(
    q: &SparqlAnalysis,
    offset: u32,
    hit: fn(&Span, u32) -> bool,
) -> Option<Target<'_>> {
    let st = q.doc.structure();
    if let Some(v) = st.vars.iter().find(|v| hit(&v.span, offset)) {
        return Some(Target::Var(v));
    }
    if let Some(p) = st.prefixes.iter().find(|p| hit(&p.name_span, offset)) {
        return Some(Target::Prefix {
            name: p.name.clone(),
            span: name_only(p.name_span.start, &p.name),
            of: PrefixOf::Line(p),
        });
    }
    let r = st.refs.iter().find(|r| hit(&r.span, offset))?;
    if let Form::PName { prefix_len } = r.form
        && offset <= r.span.start + prefix_len
    {
        let span = Span::new(r.span.start, r.span.start + prefix_len);
        return Some(Target::Prefix {
            name: span_text(q, span).to_string(),
            span,
            of: PrefixOf::Name(r),
        });
    }
    Some(Target::Term(r))
}

/// The span of prefix `name` written at `start` (its colon left out).
pub(super) fn name_only(start: u32, name: &str) -> Span {
    Span::new(start, start + name.len() as u32)
}

pub(super) fn span_text(q: &SparqlAnalysis, span: Span) -> &str {
    q.text()
        .get(span.start as usize..span.end as usize)
        .unwrap_or_default()
}

/// The prefix of a prefixed name as written (`ex` of `ex:a`).
pub(super) fn prefix_of<'a>(q: &'a SparqlAnalysis, r: &TermRef) -> Option<&'a str> {
    match r.form {
        Form::PName { prefix_len } => Some(span_text(
            q,
            Span::new(r.span.start, r.span.start + prefix_len),
        )),
        _ => None,
    }
}

/// The occurrences of the variable `v` in its scope, in text order.
pub(super) fn occurrences<'a>(q: &'a SparqlAnalysis, v: &VarOcc) -> Vec<&'a VarOcc> {
    q.doc.structure().var_occurrences(v.span.start)
}

/// `None` when the document's URI is not one ([`uri`]).
fn loc(q: &SparqlAnalysis, enc: Encoding, span: Span) -> Option<Location> {
    Some(Location {
        uri: uri(&q.uri)?,
        range: q.range(enc, span),
    })
}

/// The binding of the prefix under the cursor: the `PREFIX` line there,
/// else the source of the prefixed name's prefix.
pub(super) fn source_of(q: &SparqlAnalysis, of: &PrefixOf) -> Option<PrefixSource> {
    match of {
        PrefixOf::Line(p) => (q.doc.structure().prefixes.iter())
            .position(|d| std::ptr::eq(d, *p))
            .map(|i| PrefixSource::Declared(i as u32)),
        PrefixOf::Name(r) => r.prefix,
    }
}

/// The prefix spans (`ex` of each `ex:a`) of prefix `name` bound by
/// `source`.
fn prefix_uses<'a>(
    q: &'a SparqlAnalysis,
    name: &'a str,
    source: Option<PrefixSource>,
) -> impl Iterator<Item = Span> + 'a {
    q.doc
        .structure()
        .refs
        .iter()
        .filter(move |r| r.prefix == source && prefix_of(q, r) == Some(name))
        .map(move |r| name_only(r.span.start, name))
}

/// The name span of the `PREFIX` line `source` is, if it is one.
fn prefix_decl(q: &SparqlAnalysis, source: Option<PrefixSource>) -> Option<Span> {
    let Some(PrefixSource::Declared(i)) = source else {
        return None;
    };
    let p = q.doc.structure().prefixes.get(i as usize)?;
    Some(name_only(p.name_span.start, &p.name))
}

/// The name of the prefix at `pos` of `q` when the query takes it from
/// outside (a prefixes.ttl or the `prefixes` setting).
pub(crate) fn external_prefix_at(
    q: &SparqlAnalysis,
    enc: Encoding,
    pos: Position,
) -> Option<String> {
    match target_at(q, q.offset(enc, pos)?)? {
        Target::Prefix { name, of, .. } => {
            (source_of(q, &of) == Some(PrefixSource::External)).then_some(name)
        }
        _ => None,
    }
}

/// The prefix spans of the uses of prefix `name` that each query of `docs`
/// takes from outside.
pub(crate) fn external_prefix_uses(
    docs: &[Arc<SparqlAnalysis>],
    name: &str,
    enc: Encoding,
) -> Vec<Location> {
    let external = Some(PrefixSource::External);
    let uses = |q: &'_ Arc<SparqlAnalysis>| -> Vec<Location> {
        (prefix_uses(q, name, external).filter_map(|s| loc(q, enc, s))).collect()
    };
    docs.iter().flat_map(uses).collect()
}

pub(crate) fn definition(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    prefix_file: Option<Arc<Analysis>>,
) -> Vec<Location> {
    let Some(offset) = q.offset(enc, pos) else {
        return vec![];
    };
    let st = q.doc.structure();
    match target_at(q, offset) {
        Some(Target::Var(v)) => occurrences(q, v)
            .first()
            .and_then(|first| loc(q, enc, first.span))
            .into_iter()
            .collect(),
        Some(Target::Prefix { name, of, .. }) => {
            // The `PREFIX` line under the cursor, else the one in effect for
            // the prefixed name, else the prefixes.ttl's.
            let decl = match of {
                PrefixOf::Line(p) => Some(p),
                PrefixOf::Name(r) => match r.prefix {
                    Some(PrefixSource::Declared(i)) => st.prefixes.get(i as usize),
                    _ => None,
                },
            };
            if let Some(p) = decl {
                return loc(q, enc, p.name_span).into_iter().collect();
            }
            prefix_file
                .and_then(|pf| {
                    let p = effective(&pf, &name)?;
                    Some(Location {
                        uri: uri(&pf.uri)?,
                        range: pf.range(enc, p.name_span),
                    })
                })
                .into_iter()
                .collect()
        }
        Some(Target::Term(r)) => match r.iri.as_deref() {
            Some(iri) => rdf::descriptions(k, enc, iri, &q.uri),
            None => vec![],
        },
        None => vec![],
    }
}

/// Uses of `iri` in SPARQL documents `docs`.
fn uses_in(docs: &[&SparqlAnalysis], iri: &str, enc: Encoding) -> Vec<Location> {
    let mut out = Vec::new();
    for d in docs {
        for r in &d.doc.structure().refs {
            if r.iri.as_deref() == Some(iri) {
                out.extend(loc(d, enc, r.span));
            }
        }
    }
    out
}

/// `q` and the other SPARQL documents of the workspace, each once.
pub(super) fn with_others<'a>(
    q: &'a SparqlAnalysis,
    others: &'a [Arc<SparqlAnalysis>],
) -> Vec<&'a SparqlAnalysis> {
    std::iter::once(q)
        .chain(others.iter().map(|o| &**o).filter(|o| o.uri != q.uri))
        .collect()
}

pub(crate) fn references(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    include_declaration: bool,
    others: &[Arc<SparqlAnalysis>],
) -> Vec<Location> {
    let Some(offset) = q.offset(enc, pos) else {
        return vec![];
    };
    match target_at(q, offset) {
        Some(Target::Var(v)) => occurrences(q, v)
            .iter()
            .skip(usize::from(!include_declaration))
            .filter_map(|o| loc(q, enc, o.span))
            .collect(),
        Some(Target::Prefix { name, of, .. }) => {
            let source = source_of(q, &of);
            let mut out: Vec<Location> = Vec::new();
            if include_declaration {
                out.extend(prefix_decl(q, source).and_then(|s| loc(q, enc, s)));
            }
            out.extend(prefix_uses(q, &name, source).filter_map(|s| loc(q, enc, s)));
            out
        }
        Some(Target::Term(r)) => {
            let Some(iri) = r.iri.as_deref() else {
                return vec![];
            };
            let mut out = uses_in(&with_others(q, others), iri, enc);
            out.extend(rdf::term_references(k, enc, iri, include_declaration));
            out
        }
        None => vec![],
    }
}

pub(crate) fn highlights(
    q: &SparqlAnalysis,
    enc: Encoding,
    pos: Position,
) -> Vec<DocumentHighlight> {
    let Some(offset) = q.offset(enc, pos) else {
        return vec![];
    };
    let mk = |span: Span, write: bool| DocumentHighlight {
        range: q.range(enc, span),
        kind: Some(if write {
            DocumentHighlightKind::WRITE
        } else {
            DocumentHighlightKind::READ
        }),
    };
    match target_at(q, offset) {
        Some(Target::Var(v)) => occurrences(q, v)
            .iter()
            .map(|o| mk(o.span, o.role.binds()))
            .collect(),
        Some(Target::Prefix { name, of, .. }) => {
            let source = source_of(q, &of);
            (prefix_decl(q, source).map(|s| mk(s, true)))
                .into_iter()
                .chain(prefix_uses(q, &name, source).map(|s| mk(s, false)))
                .collect()
        }
        Some(Target::Term(r)) => match r.iri.as_deref() {
            Some(iri) => q
                .doc
                .structure()
                .refs
                .iter()
                .filter(|o| o.iri.as_deref() == Some(iri))
                .map(|o| mk(o.span, false))
                .collect(),
            None => vec![],
        },
        None => vec![],
    }
}

pub(crate) fn term_references(
    iri: &str,
    _include_declaration: bool,
    docs: &[Arc<SparqlAnalysis>],
    enc: Encoding,
) -> Vec<Location> {
    let docs: Vec<&SparqlAnalysis> = docs.iter().map(|d| &**d).collect();
    uses_in(&docs, iri, enc)
}
