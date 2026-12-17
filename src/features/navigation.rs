//! Definition, references, rename and document highlight, all keyed by IRI.
//! Cursor on the prefix part of `ex:a` (or a prefix declaration) works on the
//! prefix instead.

use super::embedded;
use super::prefixes::{Binding, Scope, Sweep, binding, recovered_names, uses_of};
use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::features::refactor::text_edits;
use crate::knowledge::{Knowledge, Source};
use crate::rdfxml::rename as rdfxml_rename;
use crate::syntax::lexer::Kind as LexKind;
use crate::syntax::names::{is_pn_local, is_pn_prefix};
use crate::syntax::{
    Form, Iri, IriKey, Node, Parsed, PrefixMap, Severity, Span, Syntax, SyntaxError, has_scheme,
    token_iri,
};
use crate::workspace::{PREFIX_FILE, as_uri, uri_to_path};
use lsp_types::*;
use rayon::prelude::*;
use rustc_hash::FxHashSet;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

pub(crate) mod jsonld;
mod owl;

pub(crate) enum Target {
    Iri(Iri),
    /// A prefix name, as used or declared in this document.
    Prefix(String),
}

pub(crate) fn target_at(a: &Analysis, offset: u32) -> Option<(Target, Span)> {
    // An XML namespace prefix is no Turtle prefix: in RDF/XML every
    // reference is its IRI, whatever part of it the cursor is on. So in an
    // OWL Functional or OWL/XML document, which records no prefix uses.
    match a.parsed.syntax {
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => {
            let r = a.ref_at(offset)?;
            return Some((Target::Iri(r.iri), r.span));
        }
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads | Syntax::JsonLd => {}
    }
    if let Some(p) = a
        .parsed
        .prefixes
        .iter()
        .find(|p| p.name_span.contains(offset))
    {
        return Some((Target::Prefix(p.name.clone()), p.name_span));
    }
    let r = a.ref_at(offset)?;
    if let Form::PName { prefix_len } = r.form
        && offset <= r.span.start + prefix_len
    {
        let name = a
            .parsed
            .prefix_uses
            .iter()
            .find(|u| u.span == r.span)?
            .name
            .to_string();
        return Some((
            Target::Prefix(name),
            Span::new(r.span.start, r.span.start + prefix_len),
        ));
    }
    Some((Target::Iri(r.iri), r.span))
}

/// `s` as the protocol's URI. A document's URI is one: the client's, or
/// [`crate::workspace::path_to_uri`]'s. An import read without a cache is
/// named by the IRI its importer wrote, which may hold what a URI may not
/// (a letter outside ASCII): its URI is that IRI escaped ([`as_uri`]), the
/// URL it was fetched from. `None` when `s` is no URI even so.
pub(crate) fn uri(s: &str) -> Option<Uri> {
    #[cfg(test)]
    URIS_PARSED.with(|c| c.set(c.get() + 1));
    Uri::from_str(s).or_else(|_| Uri::from_str(&as_uri(s))).ok()
}

/// [`uri`] for an edit: `Err` refuses the whole edit, as one without this
/// document's part would change only some of the uses.
pub(crate) fn edited_uri(s: &str) -> Result<Uri, String> {
    uri(s).ok_or_else(|| format!("can't edit {s}: it is not a valid URI"))
}

#[cfg(test)]
thread_local! {
    /// URIs this thread has parsed with [`uri`].
    static URIS_PARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A document's path for a message, else its URI.
pub(crate) fn shown(uri: &str) -> String {
    uri_to_path(uri).map_or_else(|| uri.to_string(), |p| p.display().to_string())
}

/// Whether a rename edits the workspace's RDF/XML documents (the setting
/// `rename.rdfXml`). With [`RdfXml::Refuse`], RDF/XML is read-only as for
/// every other writer ([`super::writes`]): a rename that would edit such a
/// document is refused, and none starts in one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RdfXml {
    /// Edit them ([`crate::rdfxml::rename`]), or refuse the whole rename.
    #[default]
    Edit,
    Refuse,
}

/// Why a rename that would edit RDF/XML document `a` is refused with
/// [`RdfXml::Refuse`].
fn not_edited(a: &Analysis) -> String {
    format!(
        "can't rename in {}: an RDF/XML document is not edited",
        shown(&a.uri)
    )
}

/// Why a rename cannot edit the RDF/XML, OWL Functional or OWL/XML
/// document at `uri`: its file, the line (and column, when no text shows
/// the place) and the reason.
fn refused(uri: &str, r: rdfxml_rename::Refusal) -> String {
    let column = r
        .column
        .map(|c| format!(", column {c}"))
        .unwrap_or_default();
    format!(
        "can't rename in {}: line {}{column}: {}",
        shown(uri),
        r.line,
        r.reason
    )
}

/// Why a rename in an RDF/XML document stops at an `xmlns` declaration.
const NAMESPACE_PREFIX: &str =
    "can't rename a namespace prefix in an RDF/XML document: rename a term written with it instead";

fn loc(a: &Analysis, enc: Encoding, span: Span) -> Option<Location> {
    Some(DocLocs::new(a)?.at(enc, span))
}

/// Locations in one document, its URI parsed once: a result with tens of
/// thousands of them (references on `foaf:Person` in a big file) parsed the
/// same URI for each.
struct DocLocs<'a> {
    a: &'a Analysis,
    uri: Uri,
}

impl<'a> DocLocs<'a> {
    /// `None` for a document whose URI is not one ([`uri`]): it has no
    /// location a client could open, and a result leaves it out.
    fn new(a: &'a Analysis) -> Option<Self> {
        Some(DocLocs {
            a,
            uri: uri(&a.uri)?,
        })
    }

    fn at(&self, enc: Encoding, span: Span) -> Location {
        Location {
            uri: self.uri.clone(),
            range: self.a.range(enc, span),
        }
    }
}

pub fn definition(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    prefix_file: Option<Arc<Analysis>>,
) -> Vec<Location> {
    let Some(offset) = a.offset(enc, pos) else {
        return vec![];
    };
    // A JSON-LD term: its definition's key, unless a bundled or remote
    // context defines it.
    if let Some(l) = jsonld::term_at(a, offset).and_then(|t| {
        jsonld::definition_location(a, k, enc, a.source_index.definition(t.definition))
    }) {
        return vec![l];
    }
    match target_at(a, offset) {
        Some((Target::Prefix(name), _)) => {
            // The declaration under the cursor, else the binding there.
            if let Some(p) = a
                .parsed
                .prefixes
                .iter()
                .find(|p| p.name_span.contains(offset))
            {
                return loc(a, enc, p.name_span).into_iter().collect();
            }
            let pf = prefix_file.as_deref();
            match binding(a, &name, offset, pf) {
                Some(Binding::Declared(p)) => loc(a, enc, p.name_span),
                Some(Binding::PrefixFile(p)) => pf.and_then(|pf| loc(pf, enc, p.name_span)),
                Some(Binding::Context(_) | Binding::Setting) | None => None,
            }
            .into_iter()
            .collect()
        }
        Some((Target::Iri(iri), _)) => descriptions(k, enc, &iri, &a.uri),
        None => vec![],
    }
}

/// Where the workspace describes `iri`: the document `here` first, then by
/// URI and line.
pub(crate) fn descriptions<K: IriKey + ?Sized>(
    k: &Knowledge,
    enc: Encoding,
    iri: &K,
    here: &str,
) -> Vec<Location> {
    let mut out = Vec::new();
    for d in k.descriptions(iri) {
        let Some(here) = DocLocs::new(d.analysis) else {
            continue;
        };
        for span in d.spans {
            out.push(here.at(enc, *span));
        }
    }
    out.sort_by(|x, y| {
        (x.uri.as_str() != here, x.uri.as_str(), x.range.start.line).cmp(&(
            y.uri.as_str() != here,
            y.uri.as_str(),
            y.range.start.line,
        ))
    });
    out
}

/// Where the resource's classes are described (`gy` in Neovim).
pub fn type_definition(a: &Analysis, k: &Knowledge, enc: Encoding, pos: Position) -> Vec<Location> {
    let Some(offset) = a.offset(enc, pos) else {
        return vec![];
    };
    let Some((Target::Iri(iri), _)) = target_at(a, offset) else {
        return vec![];
    };
    let mut out = Vec::new();
    for ty in k.types(&iri) {
        for d in k.descriptions(&ty) {
            let Some(here) = DocLocs::new(d.analysis) else {
                continue;
            };
            for span in d.spans {
                out.push(here.at(enc, *span));
            }
        }
    }
    out
}

/// Instances, subclasses and subproperties of the IRI under the cursor.
pub fn implementations(a: &Analysis, k: &Knowledge, enc: Encoding, pos: Position) -> Vec<Location> {
    let Some(offset) = a.offset(enc, pos) else {
        return vec![];
    };
    let Some((Target::Iri(iri), _)) = target_at(a, offset) else {
        return vec![];
    };
    // Each instance or sub term where it is linked to the IRI.
    let mut out = Vec::new();
    for (doc, related) in k.related_by_doc(&iri) {
        let other = k.doc(doc);
        let Some(here) = DocLocs::new(other) else {
            continue;
        };
        for s in related {
            for span in other.defs.get(&s).into_iter().flatten() {
                out.push(here.at(enc, *span));
            }
        }
    }
    out
}

pub fn references(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    include_decl: bool,
) -> Vec<Location> {
    let Some(offset) = a.offset(enc, pos) else {
        return vec![];
    };
    if let Some(t) = jsonld::term_at(a, offset) {
        return jsonld_references(a, k, enc, t, include_decl);
    }
    match target_at(a, offset) {
        Some((Target::Prefix(_), _)) => {
            prefix_references(a, k, enc, offset, include_decl, None, &mut |_| None).0
        }
        Some((Target::Iri(iri), _)) => term_references(k, enc, &iri, include_decl),
        None => Vec::new(),
    }
}

/// The references of the prefix at `offset` of `a`, by its binding there
/// ([`prefix_plan`], with the prefixes.ttl `file` and `file_of` as a
/// rename has them): the binding's declarations (with `include_decl`) and
/// the prefix of each use it binds, in each document it reaches. With the
/// prefixes.ttl that declares it, when that file's declaration binds it.
pub(crate) fn prefix_references<'a>(
    a: &'a Analysis,
    k: &'a Knowledge,
    enc: Encoding,
    offset: u32,
    include_decl: bool,
    file: Option<&'a Analysis>,
    file_of: &mut dyn FnMut(&str) -> Option<std::path::PathBuf>,
) -> (Vec<Location>, Option<&'a Analysis>) {
    let Some((Target::Prefix(name), _)) = target_at(a, offset) else {
        return (Vec::new(), None);
    };
    let (plan, source) = match prefix_plan(a, k, &name, offset, file, file_of) {
        Ok((plan, Some(source))) => (plan, Some(source)),
        // Bound here, by the setting or nowhere: the uses of that binding.
        _ => {
            let declared = declared_at(a, &name, offset);
            (vec![(a, declared, own_uses(a, &name, declared))], None)
        }
    };
    let mut out = Vec::new();
    for (d, own, uses) in plan {
        let Some(here) = DocLocs::new(d) else {
            continue;
        };
        if include_decl && own {
            let decls = d.parsed.prefixes.iter().filter(|p| p.name == name);
            out.extend(decls.map(|p| here.at(enc, p.name_span)));
        }
        let prefix = |u: Span| Span::new(u.start, u.start + name.len() as u32);
        out.extend(uses.into_iter().map(|u| here.at(enc, prefix(u))));
    }
    (out, source)
}

/// Whether a declaration of `a` binds prefix `name` at `offset`, or is
/// there.
fn declared_at(a: &Analysis, name: &str, offset: u32) -> bool {
    a.parsed
        .prefixes
        .iter()
        .any(|p| p.name_span.contains(offset))
        || matches!(binding(a, name, offset, None), Some(Binding::Declared(_)))
}

/// The uses of prefix `name` in `a` that a declaration of `a` binds
/// (`declared`), or those it takes from outside.
fn own_uses(a: &Analysis, name: &str, declared: bool) -> Vec<Span> {
    let mut uses = uses_of(a, name);
    uses.retain(|u| {
        matches!(binding(a, name, u.start, None), Some(Binding::Declared(_))) == declared
    });
    uses
}

/// A JSON-LD term's references: its definition's key (with `include_decl`),
/// its uses in this document and its IRI's uses in the workspace.
fn jsonld_references(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    t: jsonld::TermAt,
    include_decl: bool,
) -> Vec<Location> {
    let d = a.source_index.definition(t.definition);
    let mut out = Vec::new();
    if include_decl {
        out.extend(jsonld::definition_location(a, k, enc, d));
    }
    if let Some(here) = DocLocs::new(a) {
        out.extend(jsonld::use_spans(a, t.definition).map(|s| here.at(enc, s)));
    }
    if let Some(iri) = d.iri.as_deref() {
        out.extend(term_uses(k, enc, iri, include_decl));
    }
    let mut seen = FxHashSet::default();
    out.retain(|l| {
        let r = l.range;
        seen.insert((
            l.uri.as_str().to_string(),
            r.start.line,
            r.start.character,
            r.end.line,
            r.end.character,
        ))
    });
    out
}

/// Where the workspace's RDF documents (imports left out) use `iri` and,
/// with `include_decl`, describe it and write a JSON-LD term definition of
/// it ([`term_uses`], [`written_definitions`]).
pub(crate) fn term_references<K: IriKey + AsRef<str> + ?Sized>(
    k: &Knowledge,
    enc: Encoding,
    iri: &K,
    include_decl: bool,
) -> Vec<Location> {
    let mut out = term_uses(k, enc, iri, include_decl);
    if include_decl {
        let written = written_definitions(k, enc, iri.as_ref());
        let new: Vec<Location> = written.into_iter().filter(|l| !out.contains(l)).collect();
        out.extend(new);
    }
    out
}

/// The term definitions of IRI `iri` the workspace's JSON-LD documents
/// write: the IRI's string, or the key where the key spells it. A context
/// file read as its own document records no reference for them, but an
/// IRI rename edits them there.
fn written_definitions(k: &Knowledge, enc: Encoding, iri: &str) -> Vec<Location> {
    let mut out = Vec::new();
    let jsonld = (k.docs())
        .filter(|(_, src, d)| *src != Source::External && d.parsed.syntax == Syntax::JsonLd);
    for (_, _, d) in jsonld {
        let written = d.source_index.definitions.iter().filter(|def| {
            def.origin == crate::jsonld::source::Origin::Document && def.iri.as_deref() == Some(iri)
        });
        let spans: Vec<Span> = written.map(|def| def.iri_span.unwrap_or(def.key)).collect();
        if let Some(here) = DocLocs::new(d).filter(|_| !spans.is_empty()) {
            out.extend(spans.into_iter().map(|s| here.at(enc, s)));
        }
    }
    out
}

/// Where the workspace's RDF documents (imports left out) use `iri`; its
/// descriptions too with `include_decl`.
fn term_uses<K: IriKey + ?Sized>(
    k: &Knowledge,
    enc: Encoding,
    iri: &K,
    include_decl: bool,
) -> Vec<Location> {
    let mut out = Vec::new();
    for (_, _, other) in k
        .docs_referencing(iri)
        .filter(|(_, src, _)| *src != Source::External)
    {
        let Some(here) = DocLocs::new(other) else {
            continue;
        };
        let mut seen = FxHashSet::default();
        for r in other.refs_of(iri) {
            if (include_decl || !r.role.is_definition()) && seen.insert(r.span) {
                out.push(here.at(enc, r.span));
            }
        }
    }
    // The uses in the queries of the shapes, which no reference records.
    let Some(iri) = iri.iri_key() else {
        return out;
    };
    let shapes = k
        .docs()
        .filter(|(_, src, d)| *src != Source::External && embedded::has_queries(d));
    for (_, _, d) in shapes {
        if let Some(here) = DocLocs::new(d) {
            out.extend(
                embedded::uses(d, k, &iri)
                    .into_iter()
                    .map(|s| here.at(enc, s)),
            );
        }
    }
    out
}

pub fn highlights(a: &Analysis, enc: Encoding, pos: Position) -> Vec<DocumentHighlight> {
    let Some(offset) = a.offset(enc, pos) else {
        return vec![];
    };
    let mk = |span: Span, write: bool| DocumentHighlight {
        range: a.range(enc, span),
        kind: Some(if write {
            DocumentHighlightKind::WRITE
        } else {
            DocumentHighlightKind::READ
        }),
    };
    // A JSON-LD term: its definition, if in this document, and its uses.
    if let Some(t) = jsonld::term_at(a, offset) {
        let d = a.source_index.definition(t.definition);
        let def = (d.origin == crate::jsonld::source::Origin::Document).then_some(d.key);
        return def
            .into_iter()
            .map(|s| mk(s, true))
            .chain(jsonld::use_spans(a, t.definition).map(|s| mk(s, false)))
            .collect();
    }
    let Some((target, _)) = target_at(a, offset) else {
        return vec![];
    };
    match target {
        Target::Iri(iri) => a
            .refs_of(&iri)
            .map(|r| mk(r.span, r.role.is_definition()))
            .collect(),
        // The uses of the binding there: the document's declarations, or
        // the prefix from outside.
        Target::Prefix(name) => {
            let declared = declared_at(a, &name, offset);
            let decls = a
                .parsed
                .prefixes
                .iter()
                .filter(|p| declared && p.name == name);
            let prefix = |u: Span| Span::new(u.start, u.start + name.len() as u32);
            decls
                .map(|p| mk(p.name_span, true))
                .chain(
                    own_uses(a, &name, declared)
                        .into_iter()
                        .map(|u| mk(prefix(u), false)),
                )
                .collect()
        }
    }
}

/// What a rename at `pos` would change; `Err` for a JSON-LD term of a
/// bundled or remote context, which can't be renamed, for an `xmlns`
/// declaration in RDF/XML and for a prefix declaration in an OWL document.
/// In an RDF/XML, OWL Functional or OWL/XML document, a use written there
/// ([`written_at`]), and in RDF/XML nothing with [`RdfXml::Refuse`].
pub fn prepare_rename(
    a: &Analysis,
    enc: Encoding,
    pos: Position,
    rdfxml: RdfXml,
) -> Result<Option<PrepareRenameResponse>, String> {
    let Some(offset) = a.offset(enc, pos) else {
        return Ok(None);
    };
    match a.parsed.syntax {
        Syntax::RdfXml if rdfxml == RdfXml::Refuse => return Ok(None),
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => {
            return Ok(written_at(a, offset)?.map(|u| prepare_written(a, enc, u)));
        }
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads | Syntax::JsonLd => {}
    }
    // A JSON-LD term: its key (or a compact IRI's prefix part).
    if let Some(t) = jsonld::term_at(a, offset) {
        jsonld::check_term_renamable(a, t)?;
        return Ok(Some(PrepareRenameResponse::Range(a.range(enc, t.span))));
    }
    Ok(prepare_iri_rename(a, enc, offset))
}

/// What a rename started at `offset` of an RDF/XML, OWL Functional or
/// OWL/XML document renames: the use written there
/// ([`crate::rdfxml::rename::at`], [`owl::at`]), `None` where none is.
/// `Err` on an `xmlns` declaration, on an OWL prefix declaration (whose
/// reason is the whole message) and where an RDF/XML document cannot be
/// read. `None` in the other syntaxes, where a rename starts on a
/// [`target_at`].
fn written_at(a: &Analysis, offset: u32) -> Result<Option<owl::Use>, String> {
    match a.parsed.syntax {
        Syntax::RdfXml => {
            let base = a.parsed.document_base.as_deref();
            match rdfxml_rename::at(&a.text, base, offset).map_err(|r| refused(&a.uri, r))? {
                None => Ok(None),
                Some(rdfxml_rename::At::Namespace) => Err(NAMESPACE_PREFIX.into()),
                Some(rdfxml_rename::At::Use {
                    span,
                    iri,
                    prefixes,
                }) => Ok(Some(owl::Use {
                    span,
                    iri,
                    prefixes,
                })),
            }
        }
        Syntax::OwlFunctional | Syntax::OwlXml => owl::at(a, offset).map_err(|r| r.reason),
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads | Syntax::JsonLd => {
            Ok(None)
        }
    }
}

/// [`prepare_rename`] at a use [`written_at`]: the whole written form (a
/// value without its quotes, a name with its prefix, `<…>` with its
/// brackets), and, where the user would type another form to keep the IRI
/// (a relative value, an entity, an `rdf:ID`), that form as the
/// placeholder ([`placeholder`]).
fn prepare_written(
    a: &Analysis,
    enc: Encoding,
    owl::Use {
        span,
        iri,
        prefixes,
    }: owl::Use,
) -> PrepareRenameResponse {
    let range = a.range(enc, span);
    let written = &a.text[span.start as usize..span.end as usize];
    match placeholder(&iri, written, &prefixes) {
        None => PrepareRenameResponse::Range(range),
        Some(placeholder) => PrepareRenameResponse::RangeWithPlaceholder { range, placeholder },
    }
}

/// The name to show for a rename that starts on `written`, which names
/// `iri` where the prefixes `prefixes` are in scope: one that
/// [`renamed_iri`] reads back as `iri`, so that the name sent back
/// unchanged renames nothing. `None` when `written` is such a name; else
/// the local name of `iri` when that is; else `<iri>`. A relative
/// reference (`people/A`) is no such name: rename would read it as a local
/// name.
pub(crate) fn placeholder(iri: &str, written: &str, prefixes: &PrefixMap) -> Option<String> {
    let keeps = |name: &str| renamed_iri(iri, name, prefixes).as_deref() == Ok(iri);
    if keeps(written) {
        return None;
    }
    let cut = iri.rfind(['#', '/', ':']).map_or(0, |i| i + 1);
    let local = &iri[cut..];
    Some(if !local.is_empty() && keeps(local) {
        local.to_string()
    } else {
        format!("<{iri}>")
    })
}

fn prepare_iri_rename(a: &Analysis, enc: Encoding, offset: u32) -> Option<PrepareRenameResponse> {
    let r = a.ref_at(offset);
    // `a` has no name to change, and the text at an anchor is not the name.
    if r.is_some_and(|r| matches!(r.form, Form::A | Form::Anchor)) {
        return None;
    }
    Some(match target_at(a, offset)? {
        (Target::Prefix(_), span) => PrepareRenameResponse::Range(a.range(enc, span)),
        (Target::Iri(iri), span) => {
            let prefixes = (*Scope::at(a, offset)).clone();
            prepare_written(
                a,
                enc,
                owl::Use {
                    span,
                    iri,
                    prefixes,
                },
            )
        }
    })
}

/// Where the prefixes of a document come from, for renaming one.
pub struct PrefixScope<'a> {
    /// The prefixes.ttl that supplies the document's prefixes, if any.
    pub file: Option<Arc<Analysis>>,
    /// The prefixes.ttl that supplies the document at a URI, if any.
    pub file_of: &'a mut dyn FnMut(&str) -> Option<std::path::PathBuf>,
}

/// Rename an IRI everywhere it occurs, or a prefix: the binding of it at
/// `pos`. A prefix a declaration of the document binds there is renamed in
/// that document; one a prefixes.ttl declares is renamed there and in every
/// document that takes it from there, at each use that declaration binds
/// (before the document's own declaration of it). The queries that take it
/// from there are the caller's ([`shared_prefix_at`]).
/// `new_name` may be a local name (`robert`), a prefixed name (`ex:robert`),
/// a full IRI (`<http://...>`) or a bare absolute IRI ([`renamed_iri`]);
/// each occurrence keeps its file's style.
/// A JSON-LD term (or keyword alias) is renamed as a term
/// ([`jsonld::term_rename`]). In an RDF/XML, OWL Functional or OWL/XML
/// document, the IRI written at `pos` is renamed ([`written_at`]; the new
/// name read with the namespaces or prefixes in scope there); `Err` in
/// RDF/XML with [`RdfXml::Refuse`], at an `xmlns` declaration and at an OWL
/// prefix declaration. A prefix rename leaves these documents out: their
/// namespaces and prefixes are their own.
pub fn rename(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    new_name: &str,
    scope: PrefixScope,
    rdfxml: RdfXml,
) -> Result<WorkspaceEdit, String> {
    let offset = a.offset(enc, pos).ok_or("invalid position")?;
    match a.parsed.syntax {
        Syntax::RdfXml if rdfxml == RdfXml::Refuse => return Err(not_edited(a)),
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => {
            let u = written_at(a, offset)?.ok_or("nothing to rename here")?;
            let new_iri = renamed_iri_in(&u.iri, new_name, &u.prefixes, Some(k))?;
            let mut changes = HashMap::new();
            rename_term(k, enc, &u.iri, &new_iri, rdfxml, &mut changes)?;
            return Ok(WorkspaceEdit {
                changes: Some(changes),
                ..Default::default()
            });
        }
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads | Syntax::JsonLd => {}
    }
    if let Some(t) = jsonld::term_at(a, offset) {
        return Ok(WorkspaceEdit {
            changes: Some(jsonld::term_rename(a, k, enc, t, new_name)?),
            ..Default::default()
        });
    }
    let (target, _) = target_at(a, offset).ok_or("nothing to rename here")?;
    let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
    match target {
        Target::Prefix(old) => {
            let new = new_name.trim_end_matches(':');
            if !is_pn_prefix(new) {
                return Err(format!("'{new_name}' is not a valid prefix name"));
            }
            // The same name: nothing to write, though it is declared.
            if new == old {
                return Ok(WorkspaceEdit {
                    changes: Some(changes),
                    ..Default::default()
                });
            }
            let file = scope.file.as_deref();
            let (plan, _) = prefix_plan(a, k, &old, offset, file, scope.file_of)?;
            // Every document is checked before any is edited.
            for (d, own, uses) in &plan {
                let taken = uses_of(d, new);
                walked(1 + uses.len() + taken.len());
                let (declared, used) = if *own {
                    let declared = d.parsed.prefixes.iter().any(|p| p.name == new);
                    (declared, !taken.is_empty())
                } else {
                    // Each renamed use must read the new name as `source`'s,
                    // and no use of the new name may start to.
                    let local =
                        |at: u32| matches!(binding(d, new, at, None), Some(Binding::Declared(_)));
                    (
                        uses.iter().any(|u| local(u.start)),
                        taken.iter().any(|u| !local(u.start)),
                    )
                };
                if declared {
                    return Err(format!(
                        "prefix '{new}:' is already declared in {}",
                        shown(&d.uri)
                    ));
                }
                if used {
                    return Err(format!(
                        "prefix '{new}:' is already used in {}",
                        shown(&d.uri)
                    ));
                }
            }
            for (d, own, uses) in plan {
                // Whole tokens: the `old:` of each declaration, each `old:local`.
                let decls = d.parsed.prefixes.iter().filter(|p| own && p.name == old);
                let mut reps: Vec<(Span, String)> = decls
                    .map(|p| {
                        let colon = Span::new(p.name_span.start, p.name_span.end + 1);
                        (colon, format!("{new}:"))
                    })
                    .collect();
                reps.extend(uses.into_iter().map(|u| {
                    let local = &d.text[(u.start as usize + old.len() + 1)..u.end as usize];
                    (u, format!("{new}:{local}"))
                }));
                let edits = text_edits(d, enc, reps);
                if !edits.is_empty() || std::ptr::eq(d, a) {
                    changes.insert(edited_uri(&d.uri)?, edits);
                }
            }
        }
        Target::Iri(old) => {
            let new_iri = renamed_iri_at(a, k, offset, &old, new_name)?;
            rename_term(k, enc, &old, &new_iri, rdfxml, &mut changes)?;
        }
    }
    Ok(WorkspaceEdit {
        changes: Some(changes),
        ..Default::default()
    })
}

/// The documents where prefix `old`, as bound at `offset` of `a`, is
/// written, each with whether its own declarations of `old` are that
/// binding's (else it takes `old` from the prefixes.ttl), and the uses the
/// binding binds there. A prefix a declaration of `a` binds is `a`'s alone;
/// one the prefixes.ttl `file` declares ([`shared_source`], also given as
/// the second value) is that file's and every document's that takes its
/// prefixes from it (`file_of`), where no declaration of its own binds it.
/// Each document the file serves is listed, with no use too: a rename
/// checks the new name in each. A served document's analysis may be older
/// than the file's. `Err` for a prefix the `prefixes` setting binds.
fn prefix_plan<'a>(
    a: &'a Analysis,
    k: &'a Knowledge,
    old: &str,
    offset: u32,
    file: Option<&'a Analysis>,
    file_of: &mut dyn FnMut(&str) -> Option<std::path::PathBuf>,
) -> Result<(PrefixPlan<'a>, Option<&'a Analysis>), String> {
    let source = shared_source(a, old, offset, file)?;
    let mut plan: PrefixPlan = Vec::new();
    match source {
        None => plan.push((a, true, own_uses(a, old, true))),
        Some(source) => {
            plan.push((source, true, own_uses(source, old, true)));
            if !std::ptr::eq(source, a) {
                plan.push((a, false, own_uses(a, old, false)));
            }
            let source_path = uri_to_path(&source.uri);
            for (_, src, d) in k.docs() {
                if src == Source::External
                    || !super::writes(d.parsed.syntax)
                    || d.uri == a.uri
                    || d.uri == source.uri
                    || is_prefix_file(d)
                {
                    continue;
                }
                if source_path.is_some() && file_of(&d.uri) == source_path {
                    plan.push((d, false, own_uses(d, old, false)));
                }
            }
        }
    }
    Ok((plan, source))
}

/// [`prefix_plan`]: each document, whether its own declarations are the
/// binding's, the uses.
type PrefixPlan<'a> = Vec<(&'a Analysis, bool, Vec<Span>)>;

/// A document as a rename leaves it, for [`verified`]: its analysis before,
/// its text after, the prefixes it then takes from outside (its
/// prefixes.ttl and the settings). An RDF document has the edits that make
/// its text ([`edit_spans`]; none for one the rename reads again unedited),
/// and the text after when the caller has made it.
pub(crate) enum Renamed<'a> {
    Rdf(&'a Analysis, Option<&'a str>, Arc<PrefixMap>, &'a [Cut<'a>]),
    Sparql(&'a SparqlAnalysis, &'a str, Arc<PrefixMap>),
}

/// An edit of a text, in bytes: `.0..1` becomes `.2`.
pub(crate) type Cut<'e> = (usize, usize, &'e str);

/// The `edits` of a rename in bytes of the text, which `at` gives for a
/// position, sorted, an edit written twice once. `Err` when two of them
/// overlap, which no client applies, or one is not in the text.
pub(crate) fn edit_spans<'e>(
    edits: &'e [TextEdit],
    mut at: impl FnMut(Position) -> Option<u32>,
) -> Result<Vec<Cut<'e>>, String> {
    let mut at = |p| {
        at(p)
            .map(|o| o as usize)
            .ok_or("can't rename: an edit is not in the text")
    };
    let mut spans: Vec<Cut> = Vec::with_capacity(edits.len());
    for e in edits {
        spans.push((at(e.range.start)?, at(e.range.end)?, e.new_text.as_str()));
    }
    spans.sort_unstable();
    spans.dedup();
    let overlap = |w: &[Cut]| w[1].0 < w[0].1;
    if spans.iter().any(|(start, end, _)| end < start) || spans.windows(2).any(overlap) {
        return Err("can't rename: two edits of the rename overlap".into());
    }
    Ok(spans)
}

/// `text` with `spans` ([`edit_spans`]) made.
pub(crate) fn edited(text: &str, spans: &[Cut]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for &(start, end, new) in spans {
        out.push_str(&text[done..start]);
        out.push_str(new);
        done = end;
    }
    out.push_str(&text[done..]);
    out
}

/// Whether a rename keeps its promise: each of `docs` (the documents it
/// edits, and those that read a prefix or a context through one it edits)
/// must read after it as before, under `effect`, with no syntax error it
/// did not have. An RDF document is parsed again, with the JSON-LD contexts
/// `loader` gives (the edited ones among them), and its triples compared
/// ([`rdfxml_rename::kept`]; a query literal of a shape as a query,
/// [`embedded::query_kept`]); a query by its terms and variables
/// ([`crate::sparql::features::kept_query`]). The documents are read at the
/// same time. `Err` refuses the whole rename, with the file, the line and
/// the reason of the first document (in the order of `docs`) that would say
/// something else. An RDF/XML or OWL document is not read again: its
/// planner made this check on the same texts ([`rdfxml_rename::plan`],
/// [`owl::plan`]).
pub(crate) fn verified(
    docs: &[Renamed],
    effect: rdfxml_rename::Effect,
    loader: &dyn crate::jsonld::ContextLoader,
) -> Result<(), String> {
    // A document its tokens prove needs no parse; the others are parsed at
    // the same time.
    let proved = |d: &&Renamed| match (d, effect) {
        (Renamed::Rdf(a, _, external, spans), rdfxml_rename::Effect::Maps(old, new)) => {
            proved_by_tokens(a, spans, external, old, new)
        }
        _ => false,
    };
    #[cfg(test)]
    CHECKED.with(|c| c.set(c.get() + docs.len()));
    let docs: Vec<&Renamed> = docs.iter().filter(|d| !proved(d)).collect();
    let wrong = |d: &&Renamed| -> Option<String> {
        let (uri, kept) = match d {
            Renamed::Rdf(a, after, external, spans) => {
                #[cfg(test)]
                REPARSED.with(|c| c.set(c.get() + 1));
                let made;
                let after = match after {
                    Some(after) => *after,
                    None => {
                        made = edited(&a.text, spans);
                        made.as_str()
                    }
                };
                let reparsed = match a.parsed.syntax {
                    Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => return None,
                    Syntax::JsonLd => {
                        let cache = crate::jsonld::context::ContextCache::global();
                        crate::jsonld::parse_document_with(after, Some(&a.uri), loader, cache)
                            .parsed
                    }
                    // The graph and the errors, as the full parse has them.
                    syntax
                    @ (Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads) => {
                        let n = a.parsed.triples.len();
                        Parsed::graph_only(after, external, syntax, Some(&a.uri), n).0
                    }
                };
                let error = new_error(&a.parsed, &reparsed).map(|e| rdfxml_rename::Refusal {
                    line: rdfxml_rename::line(after, e.span.start),
                    column: None,
                    reason: format!(
                        "the new name would make the document wrong here ({})",
                        e.message()
                    ),
                });
                // A query of a shape is renamed inside its string.
                let query = |i, now: &str| embedded::query_kept(a, i, now, effect);
                let kept =
                    || rdfxml_rename::kept(&a.text, &a.parsed, after, &reparsed, effect, &query);
                (&a.uri, error.map_or_else(kept, Err))
            }
            Renamed::Sparql(q, after, external) => (
                &q.uri,
                crate::sparql::features::kept_query(q, after, external, effect),
            ),
        };
        kept.err().map(|r| refused(uri, r))
    };
    match docs.as_slice() {
        [] => None,
        [one] => wrong(one),
        many => many.par_iter().find_map_first(wrong),
    }
    .map_or(Ok(()), Err)
}

#[cfg(test)]
thread_local! {
    /// RDF documents this thread's [`verified`] has parsed again.
    static REPARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Documents this thread's [`verified`] has read, proved or parsed.
    pub(crate) static CHECKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Steps this thread's rename guards have taken: a triple or a token
    /// read, a lookup (a binary search is one), a use or a scanner event:
    /// a cost without a clock, for the tests that it grows with the input.
    pub(crate) static WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts `n` steps in [`WALKED`] (tests only).
#[inline]
pub(crate) fn walked(_n: usize) {
    #[cfg(test)]
    WALKED.with(|w| w.set(w.get() + _n));
}

/// Whether the term rename of `old` to `new` that made `spans` in `a` (a
/// Turtle or TriG document, its prefixes from outside now `external`) is
/// proved by its tokens: `a` then reads as before with `new` for `old`, and
/// needs no second parse. It is when the prefixes from outside are as they
/// were and the edits in each token they touch turn one token that reads
/// `old` (a reference of the parse, or a name of a statement error
/// recovery skipped, [`recovered_uses`]) into one IRI or prefixed-name
/// token that reads `new` with the prefixes in force there, an absolute
/// IRI or a prefixed name, which the text around it leaves one token
/// ([`one_token`]); and every reference of `old`, all of them IRIs or
/// prefixed names, is edited. The
/// tokens are then those of before but these, of the same kinds: the same
/// statements, with `new` where `old` was. The vocabulary a production
/// implies with no token of its own (`a`, a collection, a literal's
/// datatype) is RDF's or XSD's: a rename of these is not proved.
fn proved_by_tokens(a: &Analysis, spans: &[Cut], external: &PrefixMap, old: Iri, new: Iri) -> bool {
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
    let outside = |i: Iri| i.starts_with(RDF) || i.starts_with(XSD);
    if !matches!(a.parsed.syntax, Syntax::Turtle | Syntax::TriG)
        || spans.is_empty()
        || *external != *a.external
        || outside(old)
        || outside(new)
    {
        return false;
    }
    // The tokens that read `old`: each reference (true), and with a syntax
    // error the names of the skipped statements.
    let mut names: Vec<(usize, usize, bool)> = Vec::new();
    for r in a.refs_of(&old) {
        if !matches!(r.form, Form::Iri | Form::PName { .. }) {
            return false;
        }
        names.push((r.span.start as usize, r.span.end as usize, true));
    }
    // An edit no reference holds: with a syntax error, it may be in a name
    // of a skipped statement.
    names.sort_unstable();
    let held = |c: &Cut| {
        let k = names.partition_point(|n| n.0 <= c.0);
        k.checked_sub(1).is_some_and(|k| c.1 <= names[k].1)
    };
    let errors = a
        .parsed
        .errors
        .iter()
        .any(|e| e.severity == Severity::Error);
    let base = a
        .parsed
        .base
        .as_deref()
        .or(a.parsed.document_base.as_deref());
    if errors && !spans.iter().all(held) {
        // The token of each: a name, no declaration's, that reads `old`
        // and has no reference, so no statement the parse kept holds it
        // ([`recovered_names`] reads the same).
        let tokens = a.tokens_or_lexed();
        let mut skipped = Vec::new();
        for c in spans.iter().filter(|c| !held(c)) {
            let k = tokens.partition_point(|t| t.start as usize <= c.0);
            let Some(k) = k.checked_sub(1) else {
                return false;
            };
            let t = tokens[k];
            let (from, to) = (t.start as usize, t.end as usize);
            let name = matches!(t.kind, LexKind::Iri | LexKind::PName);
            if c.1 > to || !name || declares(&tokens[..k]) {
                return false;
            }
            let text = &a.text[from..to];
            let relative = text.strip_prefix('<').is_some_and(|r| !has_scheme(r));
            if relative || !reads(a, t.start, text, &old, base) {
                return false;
            }
            skipped.push((from, to, false));
        }
        names.extend(skipped);
        names.sort_unstable();
        names.dedup_by_key(|&mut (start, end, _)| (start, end));
    }
    let references = names.iter().filter(|n| n.2).count();
    let (mut edited, mut i) = (0, 0);
    while let Some(&(start, end, _)) = spans.get(i) {
        // The token the edit is in, and its text with every edit in it made
        // (a rename writes only what differs).
        let k = names.partition_point(|n| n.0 <= start);
        let Some(&(from, to, reference)) = k.checked_sub(1).map(|k| &names[k]) else {
            return false;
        };
        if end > to {
            return false;
        }
        let mut token = String::new();
        let mut at = from;
        while let Some(&(s, e, text)) = spans.get(i).filter(|c| c.0 >= from && c.1 <= to) {
            token.push_str(&a.text[at..s]);
            token.push_str(text);
            (at, i) = (e, i + 1);
        }
        token.push_str(&a.text[at..to]);
        edited += usize::from(reference);
        // A relative IRI reads with the base in force there, which the
        // last `@base` may not be.
        let absolute = token.strip_prefix('<').is_none_or(has_scheme);
        if !absolute || !one_token(a, from, to, &token) {
            return false;
        }
        if !reads(a, from as u32, &token, &new, base) {
            return false;
        }
    }
    edited == references
}

/// Whether Turtle-family token `token`, written at `offset` of `a`, reads
/// `iri` as the parse reads it ([`token_iri`], with the prefixes in scope
/// there): an IRI or a prefixed name with no escape is compared in place,
/// with no copy of the prefixes.
fn reads(a: &Analysis, offset: u32, token: &str, iri: &str, base: Option<&str>) -> bool {
    if !token.contains('\\') {
        let bracketed = token.strip_prefix('<').and_then(|t| t.strip_suffix('>'));
        match bracketed {
            Some(raw) if has_scheme(raw) && !raw.contains("/.") && !raw.contains(":.") => {
                return raw == iri;
            }
            Some(_) => {}
            None => {
                let Some((prefix, local)) = token.split_once(':') else {
                    return false;
                };
                let declared = (a.parsed.prefixes.iter().rev())
                    .find(|p| p.name == prefix && p.span.end <= offset);
                let ns = match declared {
                    Some(p) => Some(p.iri.as_str()),
                    None => a.external.get(prefix).map(String::as_str),
                };
                return ns.is_some_and(|ns| iri.strip_prefix(ns) == Some(local));
            }
        }
    }
    token_iri(token, &Scope::at(a, offset), base).as_deref() == Some(iri)
}

/// Whether the token after `before` is a declaration's prefix name or
/// IRI, or a base IRI.
fn declares(before: &[crate::syntax::lexer::Token]) -> bool {
    use LexKind::{BaseDirective, Comment, PName, PrefixDirective, SparqlBase, SparqlPrefix};
    let mut kinds = before
        .iter()
        .rev()
        .map(|t| t.kind)
        .filter(|k| *k != Comment);
    matches!(
        (kinds.next(), kinds.next()),
        (
            Some(PrefixDirective | SparqlPrefix | BaseDirective | SparqlBase),
            _
        ) | (Some(PName), Some(PrefixDirective | SparqlPrefix))
    )
}

/// Whether `text`, written for the token at bytes `start..end` of `a`, is
/// one IRI or prefixed-name token there, and the tokens around it are as
/// they were. The lexer reads no state from one token to the next, and
/// none reads past a blank; so the text must lex alone as that one token,
/// and stand where a token ends before it (a blank; `(`, `[`, `{`, `,` or
/// `;` that no backslash escapes; `^^`; or an IRI for an IRI) and where one
/// starts after it (a blank, `;`, `,`, `)`, `]`, `}`, a `.` before a blank,
/// or anything after `>`).
fn one_token(a: &Analysis, start: usize, end: usize, text: &str) -> bool {
    // A plain prefixed name (ASCII letters, digits, `_` and `-`) is one
    // name token as written; anything else is lexed.
    let word = |w: &str| {
        w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let plain = text.split_once(':').is_some_and(|(prefix, local)| {
        let starts = |w: &str, f: fn(&u8) -> bool| w.as_bytes().first().is_some_and(f);
        (prefix.is_empty() || (starts(prefix, u8::is_ascii_alphabetic) && word(prefix)))
            && starts(local, |b| b.is_ascii_alphanumeric() || *b == b'_')
            && word(local)
    });
    let iri = if plain {
        false
    } else {
        let tokens = a.parsed.syntax.tokens(text);
        let [t] = tokens.as_slice() else {
            return false;
        };
        let whole = t.start == 0 && t.end as usize == text.len() && t.error().is_none();
        if !whole || !matches!(t.kind, LexKind::Iri | LexKind::PName) {
            return false;
        }
        t.kind == LexKind::Iri
    };
    let blank = |c: Option<char>| c.is_none_or(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
    let (before, rest) = (&a.text[..start], &a.text[end..]);
    let opens = (iri && a.text[start..].starts_with('<'))
        || blank(before.chars().next_back())
        || (before.ends_with(['(', '[', '{', ',', ';'])
            && !before[..before.len() - 1].ends_with('\\'))
        || before.ends_with("^^");
    let next = rest.chars().next();
    let closes = iri
        || blank(next)
        || matches!(next, Some(';' | ',' | ')' | ']' | '}'))
        || (next == Some('.') && blank(rest[1..].chars().next()));
    opens && closes
}

/// An error of `after` that `before` does not have, when it has more
/// errors: the first with a message `before` has no error of, else the
/// first. A document that had syntax errors is still renamed.
fn new_error<'a>(before: &Parsed, after: &'a Parsed) -> Option<&'a SyntaxError> {
    fn errors(p: &Parsed) -> impl Iterator<Item = &SyntaxError> {
        p.errors.iter().filter(|e| e.severity == Severity::Error)
    }
    if errors(after).count() <= errors(before).count() {
        return None;
    }
    let had = |e: &&SyntaxError| errors(before).any(|b| b.message() == e.message());
    errors(after)
        .find(|e| !had(e))
        .or_else(|| errors(after).next())
}

/// Whether `d` is a prefixes.ttl.
fn is_prefix_file(d: &Analysis) -> bool {
    d.uri.ends_with(&format!("/{PREFIX_FILE}"))
}

/// The prefixes.ttl whose declaration of prefix `name` a rename started at
/// `offset` of `a` renames, in every document taking its prefixes from it:
/// `pf`, the one `a` takes its prefixes from, when its declaration binds
/// the prefix there; `a` itself when it is a prefixes.ttl and its own
/// declaration binds the prefix there or is at `offset`. `None` when `a`,
/// another document, binds it itself, or nothing binds it; `Err` when the
/// `prefixes` setting does.
fn shared_source<'a>(
    a: &'a Analysis,
    name: &str,
    offset: u32,
    pf: Option<&'a Analysis>,
) -> Result<Option<&'a Analysis>, String> {
    // `binding` holds after a declaration: the one at `offset` comes first.
    let declaration = a
        .parsed
        .prefixes
        .iter()
        .any(|p| p.name_span.contains(offset));
    let own = declaration
        || match binding(a, name, offset, pf) {
            Some(Binding::PrefixFile(_)) => return Ok(pf),
            Some(Binding::Setting) => {
                return Err(format!(
                    "prefix '{name}:' comes from the turtle.prefixes setting; rename it there"
                ));
            }
            Some(Binding::Declared(_)) => true,
            Some(Binding::Context(_)) | None => false,
        };
    Ok((own && is_prefix_file(a)).then_some(a))
}

/// For a rename at `offset` of `a`, whose prefixes come from `pf`: the
/// prefix there and the prefixes.ttl declaring it, when the rename renames
/// it in every document taking its prefixes from that file
/// ([`shared_source`]).
pub(crate) fn shared_prefix_at<'a>(
    a: &'a Analysis,
    offset: u32,
    pf: Option<&'a Analysis>,
) -> Option<(String, &'a Analysis)> {
    let (Target::Prefix(name), _) = target_at(a, offset)? else {
        return None;
    };
    let source = shared_source(a, &name, offset, pf).ok()??;
    Some((name, source))
}

/// [`renamed_iri_in`] for a rename started at `offset` of `a`, with the
/// prefixes in scope there ([`Scope::at`]: in JSON-LD, the prefix terms of
/// the context there); in RDF/XML, the namespaces in scope (`""` the
/// default one); in an OWL document, its prefixes ([`written_at`]).
pub(crate) fn renamed_iri_at(
    a: &Analysis,
    k: &Knowledge,
    offset: u32,
    old: &str,
    new_name: &str,
) -> Result<String, String> {
    match a.parsed.syntax {
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => {
            let prefixes = match written_at(a, offset) {
                Ok(Some(u)) => u.prefixes,
                Ok(None) | Err(_) => PrefixMap::default(),
            };
            renamed_iri_in(old, new_name, &prefixes, Some(k))
        }
        Syntax::JsonLd => renamed_iri_in(old, new_name, &Scope::at(a, offset), Some(k)),
        // A relative `<…>`, as prepareRename shows a relative use, is read
        // against the document's base.
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads => {
            let bases = Bases::of(a);
            let base = bases.at(offset).map(|b| b.as_str());
            let relative = new_name.strip_prefix('<').and_then(|n| n.strip_suffix('>'));
            let relative = relative.filter(|n| !n.trim().is_empty() && !has_scheme(n));
            let resolved = relative.and_then(|_| token_iri(new_name, &PrefixMap::default(), base));
            let new_name = resolved.map_or_else(|| new_name.to_string(), |iri| format!("<{iri}>"));
            renamed_iri_in(old, &new_name, &Scope::at(a, offset), Some(k))
        }
    }
}

/// The IRI term `old` is renamed to, from `new_name` as the user typed it,
/// read the same from every document: `<full IRI>`; a bare absolute IRI
/// (one with `://`, or whose scheme is no prefix in `prefixes`);
/// `prefix:local`; or a local name that replaces `old`'s after its last
/// `#`, `/` or `:`. `Err` for an empty name, for `prefix:local` whose
/// prefix is not in `prefixes` and is no scheme, or is the prefix of a
/// well-known vocabulary (`foaf:name` is no IRI with the scheme `foaf`),
/// and for a result that no document could hold as written
/// ([`checked_iri`]).
pub(crate) fn renamed_iri(
    old: &str,
    new_name: &str,
    prefixes: &PrefixMap,
) -> Result<String, String> {
    renamed_iri_in(old, new_name, prefixes, None)
}

/// [`renamed_iri`] for a rename over the workspace `k`: a prefix that a
/// document of the workspace declares, and that is not in `prefixes`, is
/// no scheme either.
pub(crate) fn renamed_iri_in(
    old: &str,
    new_name: &str,
    prefixes: &PrefixMap,
    k: Option<&Knowledge>,
) -> Result<String, String> {
    let bracketed = new_name.strip_prefix('<').and_then(|s| s.strip_suffix('>'));
    if bracketed.unwrap_or(new_name).trim().is_empty() {
        return Err("the new name is empty".into());
    }
    // A prefix someone binds: a prefixed name was meant.
    let bound = |p: &str| {
        crate::vocab::VOCABS.by_prefix(p).is_some() || k.is_some_and(|k| !k.bindings(p).is_empty())
    };
    let iri = if let Some(i) = bracketed {
        i.to_string()
    } else if new_name.contains("://") {
        new_name.to_string()
    } else if let Some((p, l)) = new_name.split_once(':') {
        match prefixes.get(p) {
            Some(ns) => format!("{ns}{l}"),
            None if is_scheme(p) && !bound(p) => new_name.to_string(),
            None if is_scheme(p) => {
                return Err(format!(
                    "prefix '{p}:' is not declared here: declare it, or write <{new_name}> for an IRI with this scheme"
                ));
            }
            None => return Err(format!("prefix '{p}:' is not declared")),
        }
    } else {
        let cut = old.rfind(['#', '/', ':']).map_or(0, |i| i + 1);
        format!("{}{new_name}", &old[..cut])
    };
    // The name it has: nothing to check, as nothing is written.
    if iri == old {
        return Ok(iri);
    }
    checked_iri(iri)
}

/// Whether `s` is an IRI scheme: a letter, then letters, digits, `+`, `-`
/// and `.` (RFC 3986, 3.1).
fn is_scheme(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic())
        && c.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// `iri` when every document reads it as written: a valid absolute IRI
/// with no `.` or `..` segment in its path, which a reader that resolves
/// IRIs removes (`<http://example.org/a/../b>` is `<http://example.org/b>`).
fn checked_iri(iri: String) -> Result<String, String> {
    if let Err(e) = oxiri::Iri::parse(iri.as_str()) {
        return Err(format!("'{iri}' is not a valid IRI: {e}"));
    }
    let path = iri.split(['?', '#']).next().unwrap_or(&iri);
    if path
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return Err(format!(
            "'{iri}' has a '.' or '..' segment, which is removed where the IRI is read: write the IRI it stands for"
        ));
    }
    Ok(iri)
}

/// Adds to `changes` the edits that rename IRI `old` to `new_iri` in the
/// workspace's RDF documents (imports left out), those [`Visited`] lists:
/// each use keeps its form, a prefixed name when a prefix of its document
/// shortens the new IRI. A JSON-LD document writes each use in its own
/// form, never in angle brackets ([`jsonld::iri_rename`]). An RDF/XML
/// document that uses `old` is edited by [`crate::rdfxml::rename::plan`]:
/// with [`RdfXml::Edit`], every use there or none. Such a document uses
/// every IRI its triples name, including the vocabulary a production
/// implies (`rdf:type`, `rdf:first`, `xsd:string`) and the names read from
/// an entity reference, which share its span and have no reference of
/// their own ([`rdfxml_names`]). Every OWL Functional and OWL/XML document
/// is planned by [`owl::plan`], every use there or none, which refuses one
/// whose triples name `old` with no text of their own and one with a
/// syntax error whose text may spell it. A Turtle-family document renames
/// the uses of the statements error recovery skipped too
/// ([`recovered_uses`]), and a Turtle or TriG document those of the
/// queries of its shapes ([`embedded::term_rename`]). `Err` (the whole
/// rename refused) when one RDF/XML or OWL document cannot be edited so
/// (the first, by URI, with the line and the reason), when an RDF/XML one
/// uses `old` at all with [`RdfXml::Refuse`], when a JSON-LD use cannot be
/// rewritten, when a Turtle-family document names `old` with no text
/// ([`textless`]), and when a query cannot take its edits: renaming the
/// other uses would leave a workspace that disagrees with itself. An
/// anchored use ([`Form::Anchor`]) of a Turtle-family document is left as
/// it is: its text is not the IRI.
pub(crate) fn rename_term(
    k: &Knowledge,
    enc: Encoding,
    old: &str,
    new_iri: &str,
    rdfxml: RdfXml,
    changes: &mut HashMap<Uri, Vec<TextEdit>>,
) -> Result<(), String> {
    // The name it has, as prepareRename shows it: no document changes.
    if old == new_iri {
        return Ok(());
    }
    let Visited {
        turtle,
        jsonld,
        rdfxml: rdfxml_docs,
        owl,
    } = visited(k, old);
    if rdfxml == RdfXml::Refuse
        && let Some((d, _)) = rdfxml_docs.first()
    {
        return Err(not_edited(d));
    }
    // Every RDF/XML and OWL document is planned before anything is
    // written.
    let mut planned: Vec<(&Analysis, Option<rdfxml_rename::Refusal>)> = rdfxml_docs;
    planned.extend(owl.into_iter().map(|d| (d, None)));
    planned.sort_by(|x, y| x.0.uri.cmp(&y.0.uri));
    let mut planned_changes = Vec::new();
    for (d, blocked) in planned {
        let edits = match (d.parsed.syntax, blocked, Iri::get(old)) {
            (Syntax::RdfXml, Some(r), _) => Err(r),
            (Syntax::RdfXml, None, Some(old)) => {
                rdfxml_rename::plan(&d.text, &d.parsed, old, new_iri)
            }
            (Syntax::RdfXml, None, None) => Ok(Vec::new()),
            _ => owl::plan(&d.text, &d.parsed, Iri::intern(old), new_iri),
        }
        .map_err(|r| refused(&d.uri, r))?;
        if !edits.is_empty() {
            let edits: Vec<TextEdit> = edits
                .into_iter()
                .map(|(span, new_text)| TextEdit {
                    range: d.range(enc, span),
                    new_text,
                })
                .collect();
            planned_changes.push((edited_uri(&d.uri)?, edits));
        }
    }
    // A document that says `old` with no text for it refuses the rename.
    for other in turtle.iter().chain(&jsonld) {
        if let Some(r) = textless(other, old) {
            return Err(refused(&other.uri, r));
        }
    }
    let mut jsonld_changes = jsonld::Changes {
        by_uri: std::mem::take(changes),
    };
    let refused_here = jsonld
        .into_iter()
        .try_for_each(|other| jsonld::iri_rename(other, k, enc, old, new_iri, &mut jsonld_changes));
    *changes = jsonld_changes.by_uri;
    refused_here?;
    for other in turtle {
        let mut uses: Vec<(Span, Form)> = other
            .refs_of(old)
            .filter(|r| r.form != Form::Anchor)
            .map(|r| (r.span, r.form))
            .chain(recovered_uses(other, old))
            .collect();
        uses.sort_by_key(|(s, _)| s.start);
        uses.dedup_by_key(|(s, _)| *s);
        // Each use as it is written: a prefixed name with its own prefix
        // when that still covers the new IRI, else with the prefixes in
        // scope at it; a relative IRI relative to the document's base.
        let mut scope = Sweep::new(other);
        // Read when a relative IRI is renamed.
        let mut bases = None;
        let mut reps = Vec::new();
        for (span, form) in uses {
            let written = &other.text[span.start as usize..span.end as usize];
            let text = match form {
                Form::PName { prefix_len } => {
                    let own = &written[..prefix_len as usize];
                    let scope = scope.at(span.start);
                    let local =
                        |ns: &String| new_iri.strip_prefix(ns.as_str()).filter(|l| is_pn_local(l));
                    match scope.get(own).filter(|ns| !ns.is_empty()).and_then(local) {
                        Some(local) => format!("{own}:{local}"),
                        None => scope.write(new_iri),
                    }
                }
                _ => {
                    let raw = written.trim_start_matches('<').trim_end_matches('>');
                    if has_scheme(raw) {
                        format!("<{new_iri}>")
                    } else {
                        let base = bases.get_or_insert_with(|| Bases::of(other)).at(span.start);
                        let relative = base.and_then(|b| relative(b, raw, new_iri));
                        let Some(r) = relative else {
                            return Err(refused(
                                &other.uri,
                                rdfxml_rename::Refusal {
                                    line: rdfxml_rename::line(&other.text, span.start),
                                    column: None,
                                    reason: format!(
                                        "<{raw}> is written relative to the document's base, which <{new_iri}> is not under: write it in full first"
                                    ),
                                },
                            ));
                        };
                        format!("<{r}>")
                    }
                }
            };
            reps.push((span, text));
        }
        if !reps.is_empty() {
            let uri = edited_uri(&other.uri)?;
            // The edits as they are, unless a JSON-LD rename gave some.
            match changes.entry(uri) {
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(text_edits(other, enc, reps));
                }
                std::collections::hash_map::Entry::Occupied(mut e) => {
                    e.get_mut().extend(text_edits(other, enc, reps));
                }
            }
        }
        embedded::term_rename(other, k, enc, old, new_iri, changes)?;
    }
    changes.extend(planned_changes);
    Ok(())
}

/// The relative reference to write for `new` where `raw` resolved against
/// `base`: what `new` adds to the text the resolved `raw` adds `raw` to,
/// when that is relative, not empty, and resolves to `new` from `base`.
pub(crate) fn relative(base: &oxiri::Iri<String>, raw: &str, new: &str) -> Option<String> {
    let old = base.resolve(&oxiri::IriRef::parse(raw).ok()?).ok()?;
    let head = old.as_str().strip_suffix(raw)?;
    let r = new
        .strip_prefix(head)
        .filter(|r| !r.is_empty() && !has_scheme(r))?;
    let resolved = base.resolve(&oxiri::IriRef::parse(r).ok()?).ok()?;
    (resolved.as_str() == new).then(|| r.to_string())
}

/// The documents a term rename of `old` reads (imports left out), each
/// once, by how they are edited.
struct Visited<'k> {
    /// Turtle, TriG, N-Triples and N-Quads, by URI.
    turtle: Vec<&'k Analysis>,
    /// JSON-LD, by URI.
    jsonld: Vec<&'k Analysis>,
    /// RDF/XML, by URI, with why one a syntax error may hide a use of
    /// `old` in is refused ([`rdfxml_rename::blocked`]).
    rdfxml: Vec<(&'k Analysis, Option<rdfxml_rename::Refusal>)>,
    /// Every OWL Functional and OWL/XML document, planned by [`owl::plan`].
    owl: Vec<&'k Analysis>,
}

/// The one selection of the documents a term rename of `old` reads: those
/// that reference it, and those that name it where no reference is
/// recorded. These are an RDF/XML document whose triples name it
/// ([`rdfxml_names`]) or whose broken text may spell it, every OWL
/// document, a JSON-LD document with a literal of datatype `old` (which a
/// term's `@type` gives without a reference) or a term definition of it
/// ([`jsonld::names`]), a Turtle-family document
/// whose skipped statements name it ([`recovered_uses`]), a Turtle-family
/// or JSON-LD document that says it with no text ([`textless`]), and a
/// Turtle or TriG document whose shapes hold queries
/// ([`embedded::term_rename`]).
fn visited<'k>(k: &'k Knowledge, old: &str) -> Visited<'k> {
    let iri = Iri::get(old);
    let referencing: FxHashSet<&str> = k
        .docs_referencing(old)
        .map(|(_, _, d)| d.uri.as_str())
        .collect();
    let typed = |d: &Analysis| iri.is_some_and(|i| has_datatype(d, i));
    let mut v = Visited {
        turtle: Vec::new(),
        jsonld: Vec::new(),
        rdfxml: Vec::new(),
        owl: Vec::new(),
    };
    for (_, src, d) in k.docs() {
        if src == Source::External {
            continue;
        }
        let d = &**d;
        let referenced = referencing.contains(d.uri.as_str());
        match d.parsed.syntax {
            Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads => {
                if referenced
                    || (said_without_text(old) && iri.is_some_and(|i| triples_name(d, i)))
                    || !recovered_uses(d, old).is_empty()
                    || embedded::has_queries(d)
                {
                    v.turtle.push(d);
                }
            }
            Syntax::JsonLd => {
                let said = said_without_text(old) && iri.is_some_and(|i| triples_name(d, i));
                if referenced || typed(d) || said || jsonld::names(d, old) {
                    v.jsonld.push(d);
                }
            }
            Syntax::RdfXml => {
                let blocked = rdfxml_rename::blocked(&d.text, &d.parsed, old);
                if referenced || blocked.is_some() || iri.is_some_and(|i| rdfxml_names(d, i)) {
                    v.rdfxml.push((d, blocked));
                }
            }
            Syntax::OwlFunctional | Syntax::OwlXml => v.owl.push(d),
        }
    }
    v.turtle.sort_by(|x, y| x.uri.cmp(&y.uri));
    v.jsonld.sort_by(|x, y| x.uri.cmp(&y.uri));
    v.rdfxml.sort_by(|x, y| x.0.uri.cmp(&y.0.uri));
    v
}

/// Whether a triple of `a` has a literal of datatype `iri`.
fn has_datatype(a: &Analysis, iri: Iri) -> bool {
    let typed = |n: &Node| matches!(n, Node::Literal { datatype, .. } if *datatype == iri);
    a.parsed.triples.iter().any(|t| typed(&t.o))
}

/// Whether a syntax can say `iri` with no text for it: RDF's and XSD's
/// vocabulary (`a`, a collection, a reified triple, the implied datatype
/// of a literal, JSON-LD's `@type` and native values).
pub(crate) fn said_without_text(iri: &str) -> bool {
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
    iri.starts_with(RDF) || iri.starts_with(XSD)
}

/// Why a rename of `old` cannot edit RDF document `a` (Turtle family or
/// JSON-LD): a triple of it says `old` with no text a rename could change,
/// no IRI or prefixed name of it written in the predicate, in the object,
/// or for the subject in its statement ([`said_without_text`]). The first
/// such place.
fn textless(a: &Analysis, old: &str) -> Option<rdfxml_rename::Refusal> {
    if !said_without_text(old) {
        return None;
    }
    let iri = Iri::get(old)?;
    let written = a
        .refs_of(old)
        .filter(|r| matches!(r.form, Form::Iri | Form::PName { .. }));
    let mut written: Vec<u32> = written.map(|r| r.span.start).collect();
    written.sort_unstable();
    let within = |s: Span| {
        walked(1);
        let k = written.partition_point(|&w| w < s.start);
        written.get(k).is_some_and(|&w| w < s.end)
    };
    fn names(n: &Node, iri: Iri) -> bool {
        match n {
            Node::Iri(i) => *i == iri,
            Node::Literal { datatype, .. } => *datatype == iri,
            Node::Triple(t) => names(&t.0, iri) || t.1 == iri || names(&t.2, iri),
            Node::Blank(_) => false,
        }
    }
    // A JSON-LD map whose `@index` gives `old` says it at the map, and its
    // text is the definition's, which the rename edits.
    let indexed = a.parsed.syntax == Syntax::JsonLd && {
        use crate::jsonld::source::ContextRole;
        let ix = &a.source_index;
        let index = |c: &&crate::jsonld::source::ContextString| c.role == ContextRole::Index;
        let gives = |c: &crate::jsonld::source::ContextString| {
            ix.use_at(c.span.start)
                .is_some_and(|u| u.iri.as_deref() == Some(old))
        };
        ix.context_strings.iter().filter(index).any(gives)
            || !crate::jsonld::rename::index_definitions(ix, old).is_empty()
    };
    // A subject has no span of its own: its statement's (`()` is rdf:nil).
    let statement = |t: &crate::syntax::Triple| a.parsed.statements.get(t.statement as usize);
    let at = (a.parsed.triples.iter())
        .inspect(|_| walked(1))
        .filter_map(|t| match statement(t).map(|s| s.span) {
            _ if t.p == iri && !indexed && !within(t.p_span) => Some(t.p_span.start),
            _ if names(&t.o, iri) && !within(t.o_span) => Some(t.o_span.start),
            Some(span) if names(&t.s, iri) && !within(span) => Some(span.start),
            _ => None,
        })
        .min()?;
    Some(rdfxml_rename::Refusal {
        line: rdfxml_rename::line(&a.text, at),
        column: None,
        reason: format!("<{old}> is said here with no text a rename could change"),
    })
}

/// The uses of IRI `old` in the statements of `a` that error recovery
/// skipped, which record no reference ([`recovered_names`]): each
/// prefixed name read with the prefixes in scope at it, each IRI with the
/// base of the document.
fn recovered_uses(a: &Analysis, old: &str) -> Vec<(Span, Form)> {
    let mut out = Vec::new();
    // Without a syntax error, no statement is skipped: nothing is read.
    if !a
        .parsed
        .errors
        .iter()
        .any(|e| e.severity == Severity::Error)
    {
        return out;
    }
    let mut scope = Sweep::new(a);
    let bases = Bases::of(a);
    recovered_names(a, |span, prefix| {
        let text = &a.text[span.start as usize..span.end as usize];
        // A cheap test first: the local part of `old` ends the token.
        let local = old.rsplit(['#', '/', ':']).next().unwrap_or(old);
        let tail = text.trim_end_matches('>');
        if !local.is_empty() && !tail.ends_with(local) && !tail.contains('\\') {
            return;
        }
        let form = match prefix {
            Some(p) => Form::PName {
                prefix_len: p.len() as u32,
            },
            None => Form::Iri,
        };
        let base = bases.at(span.start).map(|b| b.as_str());
        if token_iri(text, scope.at(span.start), base).as_deref() == Some(old) {
            out.push((span, form));
        }
    });
    out
}

/// The bases of a Turtle-family document, as its parse reads them: the
/// document's URL, then each `@base` or `BASE` from where it ends, read
/// against the one before.
struct Bases(Vec<(u32, Option<oxiri::Iri<String>>)>);

impl Bases {
    fn of(a: &Analysis) -> Bases {
        let url = a.parsed.document_base.clone();
        let mut bases = vec![(0, url.and_then(|u| oxiri::Iri::parse(u).ok()))];
        // No directive: nothing to look for.
        if a.parsed.base.is_none() {
            return Bases(bases);
        }
        let mut directive = false;
        for t in a.tokens_or_lexed().iter() {
            match t.kind {
                LexKind::Comment => continue,
                LexKind::Iri if directive => {
                    // As the parser reads it: escapes, a broken end.
                    let token = &a.text[t.start as usize..t.end as usize];
                    let last = bases.last().and_then(|(_, b)| b.clone());
                    let before = last.as_ref().map(|b| b.as_str());
                    let read = token_iri(token, &PrefixMap::default(), before)
                        .and_then(|i| oxiri::Iri::parse(i).ok());
                    // A base the parse cannot read leaves the one before.
                    bases.push((t.end, read.or(last)));
                }
                _ => {}
            }
            directive = matches!(t.kind, LexKind::BaseDirective | LexKind::SparqlBase);
        }
        Bases(bases)
    }

    /// The base in force at `offset`.
    fn at(&self, offset: u32) -> Option<&oxiri::Iri<String>> {
        let k = self.0.partition_point(|(from, _)| *from <= offset);
        self.0[k.saturating_sub(1)].1.as_ref()
    }
}

/// Whether `a` is an RDF/XML document whose triples name `iri`
/// ([`triples_name`]).
fn rdfxml_names(a: &Analysis, iri: Iri) -> bool {
    a.parsed.syntax == Syntax::RdfXml && triples_name(a, iri)
}

/// Whether the triples of `a` name `iri`, as subject, predicate, object or
/// datatype, or inside a triple term. In RDF/XML, OWL Functional syntax and
/// OWL/XML the references do not say it all: an entity reference stands for
/// everything read from it, and a production or an axiom implies
/// vocabulary no name is written for.
fn triples_name(a: &Analysis, iri: Iri) -> bool {
    fn names(n: &Node, iri: Iri) -> bool {
        match n {
            Node::Iri(i) => *i == iri,
            Node::Literal { datatype, .. } => *datatype == iri,
            Node::Triple(t) => names(&t.0, iri) || t.1 == iri || names(&t.2, iri),
            Node::Blank(_) => false,
        }
    }
    a.parsed
        .triples
        .iter()
        .any(|t| t.p == iri || names(&t.s, iri) || names(&t.o, iri))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_iri_must_be_a_valid_iri() {
        let prefixes: PrefixMap =
            PrefixMap::from_iter([("ex".to_string(), "http://example.org/".to_string())]);
        let old = "http://example.org/a";
        assert_eq!(
            renamed_iri(old, "b", &prefixes).unwrap(),
            "http://example.org/b"
        );
        assert_eq!(
            renamed_iri(old, "ex:c", &prefixes).unwrap(),
            "http://example.org/c"
        );
        assert_eq!(
            renamed_iri(old, "<http://example.org/-a>", &prefixes).unwrap(),
            "http://example.org/-a"
        );
        for bad in [
            "foo bar",
            "ex:foo bar",
            "<http://example.org/a b>",
            "<not an iri>",
            "<rel/ative>",
            "a<b",
            "a\"b",
            "a{b}",
        ] {
            let err = renamed_iri(old, bad, &prefixes).unwrap_err();
            assert!(err.contains("not a valid IRI"), "{bad}: {err}");
        }
        // What comes before a `:` and is no prefix is a scheme: an
        // absolute IRI, as `<...>` and anything with `://` are.
        for (name, iri) in [
            ("nope:x", "nope:x"),
            ("urn:ex:x", "urn:ex:x"),
            ("http://example.org/v#Thing", "http://example.org/v#Thing"),
            ("ex://host/x", "ex://host/x"),
            ("<foaf:name>", "foaf:name"),
        ] {
            assert_eq!(renamed_iri(old, name, &prefixes).as_deref(), Ok(iri));
        }
        // Unless it is the prefix of a well-known vocabulary, or one that a
        // document of the workspace declares: a prefixed name was meant.
        let mut k = Knowledge::default();
        let other = "@prefix mine: <http://example.org/mine#> .\nmine:a a mine:B .\n";
        let other = Analysis::new("file:///w/other.ttl".into(), other, Arc::default(), false);
        k.set("file:///w/other.ttl", Source::Open, Arc::new(other));
        for (name, k) in [("foaf:name", None), ("mine:x", Some(&k))] {
            let err = renamed_iri_in(old, name, &prefixes, k).unwrap_err();
            assert!(err.contains("is not declared"), "{name}: {err}");
        }
        assert_eq!(
            renamed_iri(old, "mine:x", &prefixes).as_deref(),
            Ok("mine:x")
        );
        assert!(
            renamed_iri(old, "_x:y", &prefixes)
                .unwrap_err()
                .contains("prefix '_x:' is not declared")
        );
        // An empty name is no name.
        for empty in ["", "  ", "<>"] {
            let err = renamed_iri(old, empty, &prefixes).unwrap_err();
            assert_eq!(err, "the new name is empty", "{empty:?}");
        }
    }

    /// A new name is read with the declarations above the cursor, not with
    /// one that comes later in the file.
    /// A4-07: a document reads `<http://example.org/a/../b>` as
    /// `<http://example.org/b>`, another term than the one typed.
    #[test]
    fn a_new_iri_that_dot_segments_change_is_refused() {
        let prefixes: PrefixMap =
            PrefixMap::from_iter([("ex".to_string(), "http://example.org/".to_string())]);
        let old = "http://example.org/a";
        for name in [
            "<http://example.org/a/../b>",
            "http://example.org/./b",
            "ex:a/../b",
            "<http://example.org/a/..>",
        ] {
            let err = renamed_iri(old, name, &prefixes).unwrap_err();
            assert!(err.contains("segment"), "{name}: {err}");
        }
        // Dots that are no segment of the path stay.
        for name in [
            "<http://example.org/a..b>",
            "<http://example.org/a?x=../b#../c>",
            "ex:.b",
        ] {
            assert!(renamed_iri(old, name, &prefixes).is_ok(), "{name}");
        }
    }

    /// The read-back check of `text` (file:///w/a.ttl) after the term
    /// rename of `old` to `new` made `edits` (each the first `needle` after
    /// the one before, and its new text): its answer, whether the tokens
    /// proved it, and how many parses it made.
    fn read_back(
        text: &str,
        edits: &[(&str, &str)],
        old: &str,
        new: &str,
    ) -> (Result<(), String>, bool, usize) {
        let a = Analysis::new("file:///w/a.ttl".into(), text, Arc::default(), true);
        let mut spans = Vec::new();
        let mut from = 0;
        for (needle, written) in edits {
            let at = from + text[from..].find(needle).unwrap();
            spans.push((at, at + needle.len(), *written));
            from = at + needle.len();
        }
        let (old, new) = (Iri::intern(old), Iri::intern(new));
        let proved = proved_by_tokens(&a, &spans, &a.external, old, new);
        let before = REPARSED.with(|c| c.get());
        let docs = [Renamed::Rdf(&a, None, a.external.clone(), &spans)];
        let effect = rdfxml_rename::Effect::Maps(old, new);
        let got = verified(&docs, effect, &crate::jsonld::NoNetwork::default());
        (got, proved, REPARSED.with(|c| c.get()) - before)
    }

    /// A term rename whose edits each replace one token by one token that
    /// reads the new IRI is read back with no parse; one the tokens do not
    /// prove is parsed again and answered as before: refused where the
    /// graph changes. The cases the proof must not take: a new name that
    /// lexes as two tokens, a prefix not declared there, an edit in a
    /// string, in a comment or in a prefix declaration, a name glued to the
    /// next one by a `.`, a use left as it was, a relative IRI.
    #[test]
    fn a_term_rename_proved_by_its_tokens_is_not_parsed_again() {
        const HEAD: &str = "@prefix ex: <http://example.org/> .\n";
        let (old, new) = ("http://example.org/old", "http://example.org/new");
        let text = format!(
            "{HEAD}ex:old ex:p <http://example.org/old>, ex:o ;\n  ex:q (ex:old) .\nex:s ex:p \"1\"^^ex:old .\n"
        );
        let all = [
            ("ex:old", "ex:new"),
            ("<http://example.org/old>", "ex:new"),
            ("ex:old", "<http://example.org/new>"),
            ("ex:old", "ex:new"),
        ];
        assert_eq!(read_back(&text, &all, old, new), (Ok(()), true, 0));
        // A rename writes only what differs, inside the token.
        let short = format!("{HEAD}ex:old ex:p ex:old .\n");
        let inside = [("old", "new"), ("old", "new")];
        assert_eq!(read_back(&short, &inside, old, new), (Ok(()), true, 0));
        // An edit past the token: parsed, and kept.
        let past = [("old ex:p", "new ex:p"), ("old", "new")];
        assert_eq!(read_back(&short, &past, old, new), (Ok(()), false, 1));
        let refused = |text: &str, edits: &[(&str, &str)], why: &str| {
            let (got, proved, parses) = read_back(text, edits, old, new);
            assert!(!proved, "{why}: proved");
            assert_eq!(parses, 1, "{why}");
            assert!(got.is_err(), "{why}: {got:?}");
        };
        let mut two = all;
        two[0].1 = "ex:new ex:o";
        refused(&text, &two, "two tokens");
        let mut undeclared = all;
        undeclared[1].1 = "nope:new";
        refused(&text, &undeclared, "an undeclared prefix");
        refused(
            &text,
            &[("ex:old", "ex:new"), ("<http://example.org/old>", "ex:new")],
            "a use left",
        );
        let string = format!("{HEAD}ex:old ex:p \"ex:old\" .\n");
        refused(
            &string,
            &[("ex:old", "ex:new"), ("ex:old", "ex:new")],
            "in a string",
        );
        let declared = format!("{HEAD}ex:old ex:p ex:o .\n");
        refused(
            &declared,
            &[
                ("<http://example.org/>", "<http://other.org/>"),
                ("ex:old", "ex:new"),
            ],
            "a prefix declaration",
        );
        // A delimiter a backslash escapes is part of the name before it.
        let escaped = format!("{HEAD}ex:s ex:p\\;<http://example.org/old> .\n");
        refused(
            &escaped,
            &[("<http://example.org/old>", "ex:new")],
            "after an escaped delimiter",
        );
        let glued = format!("{HEAD}ex:s ex:p <http://example.org/old>.ex:t ex:p ex:o .\n");
        refused(
            &glued,
            &[("<http://example.org/old>", "ex:new")],
            "glued by a dot",
        );
        // A comment changes no graph: parsed, and kept.
        let comment = format!("{HEAD}ex:old ex:p ex:o . # ex:old\n");
        let edits = [("ex:old", "ex:new"), ("ex:old", "ex:new")];
        assert_eq!(read_back(&comment, &edits, old, new), (Ok(()), false, 1));
        // With a syntax error: a name of a skipped statement is proved as a
        // reference is; the IRI of a declaration is no name.
        let broken = format!("{HEAD}ex:old ex:p ex:o .\nex:x ex:p ex:o ,, ex:old .\n");
        let edits = [("ex:old", "ex:new"), ("ex:old", "ex:new")];
        assert_eq!(read_back(&broken, &edits, old, new), (Ok(()), true, 0));
        let declaring =
            format!("{HEAD}@prefix o: <http://example.org/old> .\nex:old ex:p ex:o ,, .\n");
        let edits = [
            ("<http://example.org/old>", "<http://example.org/new>"),
            ("ex:old", "ex:new"),
        ];
        assert!(!read_back(&declaring, &edits, old, new).1);
        // A relative IRI reads with the base in force, which the proof
        // does not know: parsed.
        let relative = "<old> <p> <o> .\n";
        let edits = [("<old>", "<new>")];
        let got = read_back(relative, &edits, "file:///w/old", "file:///w/new");
        assert_eq!(got, (Ok(()), false, 1));
    }

    /// Ticket 15: a JSON-LD document that writes a term definition for an
    /// IRI (a context file read as its own document has no data, so no
    /// reference) is where a rename edits it: references list the IRI's
    /// string, or the key where the key spells the IRI.
    #[test]
    fn references_list_the_definitions_a_json_ld_document_writes() {
        let text = r#"{"@context":{"@vocab":"http://example.org/","Pump":"http://example.org/Pump","flow":{"@type":"@id"}}}"#;
        let mut k = Knowledge::default();
        let a = Analysis::new("file:///w/ctx.jsonld".into(), text, Arc::default(), true);
        k.set("file:///w/ctx.jsonld", Source::Open, Arc::new(a));
        let at = |iri: &str| -> Vec<String> {
            let locs = term_references(&k, Encoding::Utf8, iri, true);
            let range = |l: &Location| (l.range.start.character, l.range.end.character);
            let spans = locs.iter().map(range);
            spans
                .map(|(s, e)| text[s as usize..e as usize].to_string())
                .collect()
        };
        assert_eq!(at("http://example.org/Pump"), ["http://example.org/Pump"]);
        assert_eq!(at("http://example.org/flow"), ["flow"]);
    }

    /// Review finding 10 (1): the check for a use with no text looked each
    /// triple up in every written use (N times N); it searches them sorted.
    #[test]
    fn the_check_for_uses_with_no_text_is_linear() {
        let steps = |n: usize| {
            let head = "@prefix ex: <http://example.org/> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";
            let body: String = (0..n)
                .map(|i| format!("ex:s{i} ex:p \"{i}\"^^xsd:string .\n"))
                .collect();
            let a = Analysis::new(
                "file:///w/a.ttl".into(),
                &format!("{head}{body}"),
                Arc::default(),
                true,
            );
            let old = "http://www.w3.org/2001/XMLSchema#string";
            WALKED.with(|w| w.set(0));
            assert_eq!(textless(&a, old), None);
            WALKED.with(|w| w.get())
        };
        let (small, large) = (steps(2_000), steps(4_000));
        eprintln!("uses with no text: 2,000 took {small} steps, 4,000 took {large}");
        assert!(
            large * 100 <= small * 205,
            "2,000 uses took {small} steps, 4,000 took {large}"
        );
    }

    /// The bases of a file with a broken `@base` are read without a panic:
    /// the IRI that does not close (and ends in a wide character) leaves the
    /// base before it.
    #[test]
    fn a_broken_base_leaves_the_base_before_it() {
        for broken in [
            "<http://b.example/\u{e9}",
            "<http://b.example/\u{e9} .",
            "<\u{e9}>",
        ] {
            let text =
                format!("@base <http://a.example/> .\n<x> a <C> .\n@base {broken}\n<y> a <C> .\n");
            let a = Analysis::new("file:///w/a.ttl".into(), &text, Arc::default(), true);
            let bases = Bases::of(&a);
            let at = |needle: &str| {
                bases
                    .at(text.find(needle).unwrap() as u32)
                    .map(|b| b.to_string())
            };
            assert_eq!(at("<x>").as_deref(), Some("http://a.example/"), "{broken}");
            let _ = at("<y>");
        }
    }

    /// Re-check 3: a term rename lexes the documents it edits, and no
    /// other: a valid closed file beside them, with an `@base`, is not read
    /// again for names a syntax error may hide.
    #[test]
    fn a_term_rename_lexes_only_the_documents_it_edits() {
        let head = "@base <http://example.org/> .\n@prefix ex: <http://example.org/> .\n";
        let edited = format!("{head}ex:old ex:p ex:o .\n");
        let other = format!("{head}ex:a ex:p ex:o .\n");
        let mut k = Knowledge::default();
        for (i, text) in [&edited, &edited]
            .into_iter()
            .chain([&other; 10])
            .enumerate()
        {
            let uri = format!("file:///w/f{i}.ttl");
            k.set(
                &uri,
                Source::Disk,
                Arc::new(Analysis::new(uri.clone(), text, Arc::default(), false)),
            );
        }
        let lexed = || crate::syntax::lexer::LEXED.with(|c| c.get());
        let before = lexed();
        let mut changes = HashMap::new();
        let (old, new) = ("http://example.org/old", "http://example.org/new");
        rename_term(&k, Encoding::Utf8, old, new, RdfXml::Edit, &mut changes).unwrap();
        assert_eq!(changes.len(), 2);
        assert!(
            lexed() - before <= 2 * edited.len() + 64,
            "lexed {} bytes",
            lexed() - before
        );
    }

    /// B1/S8/B7: `a` names `rdf:type`, a plain string `xsd:string` and a
    /// number its datatype, with no text a rename could change. Renaming
    /// such an IRI from a use written out is refused at the first place
    /// that names it so, in a file that writes it too and in one that does
    /// not.
    #[test]
    fn a_term_named_without_text_refuses_the_rename() {
        const HEAD: &str = "@prefix ex: <http://example.org/> .\n@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";
        let rdf_type = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
        let xsd = |l: &str| format!("http://www.w3.org/2001/XMLSchema#{l}");
        let cases = [
            (
                rdf_type.to_string(),
                "ex:t rdf:type ex:C .",
                "ex:s a ex:C .",
            ),
            (
                xsd("string"),
                "ex:t ex:p \"x\"^^xsd:string .",
                "ex:s ex:p \"1\" .",
            ),
            (
                xsd("integer"),
                "ex:t ex:p \"1\"^^xsd:integer .",
                "ex:s ex:p 1 .",
            ),
        ];
        for (old, written, implied) in &cases {
            for (a_text, b_text) in [
                (format!("{HEAD}{written}\n"), format!("{HEAD}{implied}\n")),
                (
                    format!("{HEAD}{written}\n{implied}\n"),
                    format!("{HEAD}ex:z ex:q ex:r .\n"),
                ),
            ] {
                let mut k = Knowledge::default();
                for (name, text) in [("a.ttl", &a_text), ("b.ttl", &b_text)] {
                    let uri = format!("file:///w/{name}");
                    let a = Analysis::new(uri.clone(), text, Arc::default(), true);
                    k.set(&uri, Source::Open, Arc::new(a));
                }
                let mut changes = HashMap::new();
                let new = "http://example.org/new";
                let got = rename_term(&k, Encoding::Utf8, old, new, RdfXml::Edit, &mut changes);
                let err = got.expect_err(&format!("{old} renamed:\n{a_text}{b_text}"));
                let file = if b_text.contains(implied) {
                    "b.ttl"
                } else {
                    "a.ttl"
                };
                let line = if file == "b.ttl" { "line 4" } else { "line 5" };
                assert!(err.contains(file) && err.contains(line), "{old}: {err}");
            }
        }
    }

    /// B1/S8/B8: a use keeps the prefix it is written with when that
    /// prefix still covers the new IRI: of two names for one namespace,
    /// and of two nested namespaces, the one the use has.
    #[test]
    fn a_renamed_name_keeps_its_prefix() {
        let text = "@prefix o: <http://www.w3.org/ns/org#> .\n@prefix org: <http://www.w3.org/ns/org#> .\norg:Role a o:Class .\n";
        let iri = "http://www.w3.org/ns/org#";
        let role = (&*format!("{iri}Role"), &*format!("{iri}Position"));
        assert_eq!(
            renamed(text, "", "", role),
            text.replace("org:Role", "org:Position")
        );
        let text = "@prefix e: <http://e.example/> .\n@prefix et: <http://e.example/Th> .\ne:Thing e:p et:ing .\n";
        let thing = ("http://e.example/Thing", "http://e.example/Thingy");
        // Both uses name it: each keeps its own prefix.
        let both = text
            .replace("e:Thing ", "e:Thingy ")
            .replace("et:ing ", "et:ingy ");
        assert_eq!(renamed(text, "", "", thing), both);
    }

    #[test]
    fn a_new_name_reads_with_the_prefixes_in_scope_at_the_cursor() {
        let text = "@prefix p: <http://one/> .\np:s p:l p:old .\n@prefix p: <http://two/> .\n";
        assert_eq!(
            renamed(text, "old", "p:new", ("", "")),
            "@prefix p: <http://one/> .\np:s p:l p:new .\n@prefix p: <http://two/> .\n"
        );
    }

    /// Go to definition on a prefix from a prefixes.ttl that declares it
    /// twice lands on the declaration that holds: the last one.
    #[test]
    fn definition_of_a_shared_prefix_is_its_last_declaration() {
        let pf_text = "@prefix ex: <urn:one:> .\n@prefix ex: <urn:two:> .\n";
        let pf = Arc::new(Analysis::new(
            "file:///w/prefixes.ttl".into(),
            pf_text,
            Arc::default(),
            false,
        ));
        let external = Arc::new(PrefixMap::from_iter([(
            "ex".to_string(),
            "urn:two:".to_string(),
        )]));
        let k = Knowledge::default();
        let text = "ex:a ex:b ex:c .\n";
        let a = Analysis::new("file:///w/a.ttl".into(), text, external.clone(), true);
        let at = a.position(Encoding::Utf8, 1);
        let found = definition(&a, &k, Encoding::Utf8, at, Some(pf.clone()));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].uri.as_str().ends_with("/prefixes.ttl"));
        assert_eq!(found[0].range.start, Position::new(1, 8));
        // The same from a query.
        let query = "SELECT * WHERE { ?s ex:p ?o }\n";
        let q = crate::analysis::SparqlAnalysis::new("file:///w/q.rq".into(), query, external);
        let at = q.position(Encoding::Utf8, query.find("ex:p").unwrap() as u32 + 1);
        let found = crate::sparql::features::definition(&q, &k, Encoding::Utf8, at, Some(pf));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].range.start, Position::new(1, 8));
    }

    /// In a query, go to definition on the name of a `PREFIX` line stays on
    /// it, and a prefixed name goes to the line that holds for it.
    #[test]
    fn definition_in_a_query_finds_the_prefix_line_in_scope() {
        let query = "PREFIX ex: <http://one/>\nINSERT DATA { ex:a ex:b ex:c } ;\nPREFIX ex: <http://two/>\nINSERT DATA { ex:d ex:e ex:f }\n";
        let q =
            crate::analysis::SparqlAnalysis::new("file:///w/q.ru".into(), query, Arc::default());
        let k = Knowledge::default();
        let line_of = |needle: &str| {
            let at = q.position(Encoding::Utf8, query.find(needle).unwrap() as u32 + 1);
            let found = crate::sparql::features::definition(&q, &k, Encoding::Utf8, at, None);
            assert_eq!(found.len(), 1, "{needle}: {found:?}");
            found[0].range.start.line
        };
        assert_eq!(line_of("ex:a"), 0);
        assert_eq!(line_of("ex: <http://two/>"), 2);
        assert_eq!(line_of("ex:d"), 2);
    }

    /// A new name reads the same from every kind of document: only the
    /// prefixes in scope at the cursor differ.
    #[test]
    fn a_new_name_reads_the_same_from_every_origin() {
        let ttl = turtle_doc(
            &in_w("a.ttl").1,
            "@prefix ex: <http://example.org/> .\nex:a ex:p ex:o .\n",
        );
        let owl_text = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n<rdf:Description rdf:about=\"http://example.org/a\"><ex:p rdf:resource=\"http://example.org/o\"/></rdf:Description>\n</rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            in_w("a.owl").1,
            owl_text,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        let json_text = "{\"@context\": {\"ex\": \"http://example.org/\"}, \"@id\": \"ex:a\", \"ex:p\": {\"@id\": \"ex:o\"}}\n";
        let json = Arc::new(Analysis::with_syntax(
            in_w("a.jsonld").1,
            json_text,
            Arc::default(),
            true,
            Syntax::JsonLd,
        ));
        let ofn_text =
            "Prefix(ex:=<http://example.org/>)\nOntology(\nDeclaration(Class(ex:a))\n)\n";
        let ofn = turtle_doc(&in_w("a.ofn").1, ofn_text);
        assert_eq!(ofn.parsed.syntax, Syntax::OwlFunctional);
        let old = "http://example.org/a";
        let docs = [
            (&ttl, offset_of(&ttl.text, "ex:a", 3)),
            (&owl, offset_of(owl_text, "example.org/a", 3)),
            (&json, offset_of(json_text, "ex:a", 3)),
            (&ofn, offset_of(ofn_text, "ex:a", 3)),
        ];
        for name in [
            "b",
            "ex:b",
            "<http://example.com/b>",
            "http://example.com/b",
            "urn:ex:b",
            "nope:b",
            "",
            "<>",
            "a b",
            "_x:b",
        ] {
            let got: Vec<Result<String, String>> = docs
                .iter()
                .map(|(a, at)| renamed_iri_at(a, &Knowledge::default(), *at, old, name))
                .collect();
            assert!(got.iter().all(|g| *g == got[0]), "{name:?}: {got:?}");
        }
    }

    /// A Turtle file and an OWL Functional file that use the same terms.
    const OFN_TTL: &str = "@prefix ex: <http://example.org/> .\nex:x a ex:A .\n";
    const OFN: &str = "Prefix(ex:=<http://example.org/>)\nOntology(<http://example.org/o>\nDeclaration(Class(ex:A))\nSubClassOf(ex:A <http://example.org/B>)\n)\n";

    /// A rename edits an OWL Functional document as a Turtle one, and the
    /// same from either: each use keeps its form. One can start in it, on
    /// a prefixed name or a full IRI, which prepare-rename gives whole, but
    /// not on the name of a prefix declaration.
    #[test]
    fn a_rename_edits_turtle_and_functional_documents_from_either() {
        let (_, ttl_uri) = in_w("a.ttl");
        let (_, ofn_uri) = in_w("onto.ofn");
        let ttl = turtle_doc(&ttl_uri, OFN_TTL);
        let ofn = turtle_doc(&ofn_uri, OFN);
        assert_eq!(ofn.parsed.syntax, Syntax::OwlFunctional);
        assert!(ofn.parsed.errors.is_empty(), "{:?}", ofn.parsed.errors);
        let mut k = Knowledge::default();
        k.set(&ttl_uri, Source::Open, ttl.clone());
        k.set(&ofn_uri, Source::Open, ofn.clone());
        let want_ofn = OFN.replace("ex:A", "ex:C");
        for (a, at) in [
            (&ttl, offset_of(OFN_TTL, "ex:A", 3)),
            (&ofn, offset_of(OFN, "ex:A", 3)),
        ] {
            let edit = renamed_at(a, &k, a.position(Encoding::Utf8, at), "C").unwrap();
            assert_eq!(edit.changes.as_ref().unwrap().len(), 2, "{}", a.uri);
            assert_eq!(
                edited(&ttl, &edit),
                OFN_TTL.replace("ex:A", "ex:C"),
                "{}",
                a.uri
            );
            assert_eq!(edited(&ofn, &edit), want_ofn, "{}", a.uri);
        }
        // `rename.rdfXml` off governs RDF/XML only.
        let at = ofn.position(Encoding::Utf8, offset_of(OFN, "ex:A", 3));
        let scope = PrefixScope {
            file: None,
            file_of: &mut |_| None,
        };
        let edit = rename(&ofn, &k, Encoding::Utf8, at, "C", scope, RdfXml::Refuse).unwrap();
        assert_eq!(edited(&ofn, &edit), want_ofn);
        // A full IRI stays one.
        let at = ofn.position(Encoding::Utf8, offset_of(OFN, "<http://example.org/B>", 3));
        let edit = renamed_at(&ofn, &k, at, "ex:D").unwrap();
        assert_eq!(
            edited(&ofn, &edit),
            OFN.replace("<http://example.org/B>", "<http://example.org/D>")
        );
        // Prepare-rename: the written form, brackets and prefix included.
        let range = |needle: &str| {
            let start = offset_of(OFN, needle, 0);
            let span = Span::new(start, start + needle.len() as u32);
            Ok(Some(PrepareRenameResponse::Range(
                ofn.range(Encoding::Utf8, span),
            )))
        };
        for (needle, plus) in [("ex:A", 1), ("<http://example.org/B>", 5)] {
            let at = ofn.position(Encoding::Utf8, offset_of(OFN, needle, plus));
            assert_eq!(
                prepare_rename(&ofn, Encoding::Utf8, at, RdfXml::Edit),
                range(needle),
                "{needle}"
            );
        }
        // No prefix is renamed there, and nothing on a keyword.
        let prefix =
            "can't rename a prefix in an OWL document: rename a term written with it instead";
        let at = ofn.position(Encoding::Utf8, offset_of(OFN, "ex:=", 1));
        assert_eq!(
            prepare_rename(&ofn, Encoding::Utf8, at, RdfXml::Edit),
            Err(prefix.to_string())
        );
        assert_eq!(renamed_at(&ofn, &k, at, "ey").unwrap_err(), prefix);
        let at = ofn.position(Encoding::Utf8, offset_of(OFN, "SubClassOf", 2));
        assert_eq!(
            prepare_rename(&ofn, Encoding::Utf8, at, RdfXml::Edit),
            Ok(None)
        );
        assert_eq!(
            renamed_at(&ofn, &k, at, "C").unwrap_err(),
            "nothing to rename here"
        );
    }

    /// An OWL Functional document with a syntax error that may spell the
    /// renamed IRI refuses the whole rename, though no use of it is read
    /// there: nothing is added to the changes, not even the other files'.
    #[test]
    fn a_broken_functional_document_refuses_the_whole_rename() {
        let (_, ttl_uri) = in_w("a.ttl");
        let (_, ofn_uri) = in_w("a.ofn");
        let (broken_path, broken_uri) = in_w("broken.ofn");
        let broken_text = "Prefix(ex:=<http://example.org/>)\nOntology(\nSubClassOf(ex:A)\n)\n";
        let broken = turtle_doc(&broken_uri, broken_text);
        assert!(!broken.parsed.errors.is_empty());
        let a = Iri::intern("http://example.org/A");
        assert!(broken.parsed.refs.iter().all(|r| r.iri != a));
        assert!(!triples_name(&broken, a));
        let ttl = turtle_doc(&ttl_uri, OFN_TTL);
        let mut k = Knowledge::default();
        k.set(&ttl_uri, Source::Open, ttl.clone());
        k.set(&ofn_uri, Source::Open, turtle_doc(&ofn_uri, OFN));
        k.set(&broken_uri, Source::Disk, broken);
        let mut changes = HashMap::new();
        let err = rename_term(
            &k,
            Encoding::Utf8,
            "http://example.org/A",
            "http://example.org/C",
            RdfXml::Edit,
            &mut changes,
        )
        .unwrap_err();
        let want = format!(
            "can't rename in {}: line 3: the document has a syntax error (",
            broken_path.display()
        );
        assert!(err.starts_with(&want), "{err}");
        assert!(
            err.ends_with("): it is not edited until it is fixed"),
            "{err}"
        );
        assert!(changes.is_empty(), "{changes:?}");
        let at = ttl.position(Encoding::Utf8, offset_of(OFN_TTL, "ex:A", 3));
        assert_eq!(renamed_at(&ttl, &k, at, "C").unwrap_err(), err);
    }

    /// A Turtle, an OWL Functional and an OWL/XML file that use one class:
    /// a rename started in any of them, at any form of it, gives the same
    /// new IRI and edits all three, each use in its own form. An OWL/XML
    /// file that writes the class through an entity refuses the whole
    /// rename: nothing is added to the changes, not even the other files'.
    #[test]
    fn a_rename_edits_turtle_functional_and_owl_xml_documents_from_each() {
        const OWX: &str = "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/x\">\n<Prefix name=\"ex\" IRI=\"http://example.org/\"/>\n<Declaration><Class abbreviatedIRI=\"ex:A\"/></Declaration>\n<SubClassOf><Class IRI=\"http://example.org/A\"/><Class abbreviatedIRI=\"ex:B\"/></SubClassOf>\n</Ontology>\n";
        let (_, ttl_uri) = in_w("a.ttl");
        let (_, ofn_uri) = in_w("onto.ofn");
        let (owx_path, owx_uri) = in_w("onto.owx");
        let ttl = turtle_doc(&ttl_uri, OFN_TTL);
        let ofn = turtle_doc(&ofn_uri, OFN);
        let owx = turtle_doc(&owx_uri, OWX);
        assert_eq!(owx.parsed.syntax, Syntax::OwlXml);
        assert!(owx.parsed.errors.is_empty(), "{:?}", owx.parsed.errors);
        let mut k = Knowledge::default();
        k.set(&ttl_uri, Source::Open, ttl.clone());
        k.set(&ofn_uri, Source::Open, ofn.clone());
        k.set(&owx_uri, Source::Open, owx.clone());
        let want = [
            (&ttl, OFN_TTL.replace("ex:A", "ex:C")),
            (&ofn, OFN.replace("ex:A", "ex:C")),
            (
                &owx,
                OWX.replace("ex:A", "ex:C")
                    .replace("http://example.org/A", "http://example.org/C"),
            ),
        ];
        let origins = [
            (&ttl, offset_of(OFN_TTL, "ex:A", 3)),
            (&ofn, offset_of(OFN, "ex:A", 1)),
            (&owx, offset_of(OWX, "ex:A", 3)),
            (&owx, offset_of(OWX, "http://example.org/A", 5)),
        ];
        for (a, at) in origins {
            for name in ["C", "ex:C", "<http://example.org/C>"] {
                let edit = renamed_at(a, &k, a.position(Encoding::Utf8, at), name).unwrap();
                assert_eq!(edit.changes.as_ref().unwrap().len(), 3, "{} {name}", a.uri);
                for (d, text) in &want {
                    assert_eq!(edited(d, &edit), *text, "from {} {name}: {}", a.uri, d.uri);
                }
            }
        }
        // The class written through an entity, which no edit rewrites.
        let anchored = "<?xml version=\"1.0\"?>\n<!DOCTYPE Ontology [<!ENTITY ex \"http://example.org/\">]>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/x\">\n<Declaration><Class IRI=\"&ex;A\"/></Declaration>\n</Ontology>\n";
        let anchored = turtle_doc(&owx_uri, anchored);
        assert!(
            anchored.parsed.errors.is_empty(),
            "{:?}",
            anchored.parsed.errors
        );
        k.set(&owx_uri, Source::Disk, anchored);
        let mut changes = HashMap::new();
        let err = rename_term(
            &k,
            Encoding::Utf8,
            "http://example.org/A",
            "http://example.org/C",
            RdfXml::Edit,
            &mut changes,
        )
        .unwrap_err();
        assert_eq!(
            err,
            format!(
                "can't rename in {}: line 4: the IRI is written with an entity or character reference, which a rename does not rewrite",
                owx_path.display()
            )
        );
        assert!(changes.is_empty(), "{changes:?}");
        for (a, at) in &origins[..2] {
            let at = a.position(Encoding::Utf8, *at);
            assert_eq!(renamed_at(a, &k, at, "C").unwrap_err(), err, "{}", a.uri);
        }
    }

    /// An import read without a cache is named by its IRI, and an IRI may
    /// hold letters a URI must escape: asking for a location in it panicked.
    /// Its URI is the IRI escaped; a name that is no URI even so has no
    /// location, and an edit of it is refused.
    #[test]
    fn a_document_named_by_an_iri_has_an_escaped_uri_and_one_that_is_no_uri_has_none() {
        let text = "@prefix ex: <http://example.org/> .\nex:a a ex:C .\nex:b ex:p ex:a .\n";
        let doc = |uri: &str| {
            Arc::new(Analysis::new(
                uri.into(),
                text,
                Arc::new(PrefixMap::default()),
                true,
            ))
        };
        let good = "file:///w/a.ttl";
        let (import, escaped) = (
            "http://example.org/données.ttl",
            "http://example.org/donn%C3%A9es.ttl",
        );
        let no_uri = "http://example.org/a#b#c";
        assert_eq!(uri(good).unwrap().as_str(), good);
        assert_eq!(uri(import).unwrap().as_str(), escaped);
        assert_eq!(
            uri("file:///w/a [1].ttl").unwrap().as_str(),
            "file:///w/a%20%5B1%5D.ttl"
        );
        for not_one in [no_uri, "http://[x/a", "1:a"] {
            assert_eq!(uri(not_one), None, "{not_one}");
        }
        let mut k = Knowledge::default();
        k.set(good, Source::Open, doc(good));
        k.add_external(import, doc(import));
        k.set(no_uri, Source::Disk, doc(no_uri));
        let iri = "http://example.org/a";
        let enc = Encoding::Utf16;
        let files = |locations: Vec<Location>| -> Vec<String> {
            locations.iter().map(|l| l.uri.to_string()).collect()
        };
        // References leave imports out; definitions list them.
        assert_eq!(files(term_references(&k, enc, iri, false)), [good]);
        assert_eq!(files(descriptions(&k, enc, iri, good)), [good, escaped]);
        let a = k.get(good).unwrap().clone();
        let at = a.position(enc, text.find("ex:a a").unwrap() as u32 + 3);
        assert_eq!(files(references(&a, &k, enc, at, false)), [good]);
        assert_eq!(files(definition(&a, &k, enc, at, None)), [good, escaped]);

        let mut changes = HashMap::new();
        let refused = rename_term(
            &k,
            enc,
            iri,
            "http://example.org/z",
            RdfXml::Edit,
            &mut changes,
        );
        assert!(refused.unwrap_err().contains("not a valid URI"));
    }

    /// A result with a location per use parsed the document's URI for each
    /// (75,000 locations: 349 ms). It is parsed once per document.
    #[test]
    fn a_document_s_uri_is_parsed_once_for_all_its_locations() {
        let mut text = String::from("@prefix ex: <http://example.org/> .\n");
        for i in 0..300 {
            text.push_str(&format!("ex:s{i} a ex:C ; ex:p ex:C .\n"));
        }
        let other = text.replace("ex:s", "ex:t");
        let doc = |uri: &str, text: &str| {
            Arc::new(Analysis::new(
                uri.into(),
                text,
                Arc::new(PrefixMap::default()),
                true,
            ))
        };
        let (a, b) = (
            doc("file:///w/a.ttl", &text),
            doc("file:///w/b.ttl", &other),
        );
        let mut k = Knowledge::default();
        k.set("file:///w/a.ttl", Source::Open, a.clone());
        k.set("file:///w/b.ttl", Source::Open, b.clone());
        let at = a.position(Encoding::Utf16, text.find("ex:C ;").unwrap() as u32 + 3);
        let before = URIS_PARSED.with(|c| c.get());
        let refs = references(&a, &k, Encoding::Utf16, at, true);
        assert_eq!(refs.len(), 1200, "600 uses of ex:C in each file");
        assert_eq!(
            URIS_PARSED.with(|c| c.get()) - before,
            2,
            "one per document"
        );
        let found = definition(&a, &k, Encoding::Utf16, at, None);
        assert!(found.len() <= 1);
        assert!(refs.iter().all(|l| l.uri.as_str().ends_with(".ttl")));
    }

    /// The triples of `text`, sorted, for comparing graphs.
    fn graph(text: &str) -> Vec<String> {
        let p = crate::syntax::parse(text, &PrefixMap::default(), Default::default());
        assert!(p.errors.is_empty(), "{text}: {:?}", p.errors);
        let mut t: Vec<String> = p
            .triples
            .iter()
            .map(|t| format!("{:?} {:?} {:?}", t.s, t.p, t.o))
            .collect();
        t.sort();
        t
    }

    /// `text` (as file:///w/a.ttl) after a rename to `new_name` at the
    /// first `needle`, or of the term `old` to `new` when `needle` is empty.
    fn renamed(text: &str, needle: &str, new_name: &str, terms: (&str, &str)) -> String {
        let a = Arc::new(Analysis::new(
            "file:///w/a.ttl".into(),
            text,
            Arc::default(),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/a.ttl", Source::Open, a.clone());
        let edits = if needle.is_empty() {
            let mut changes = HashMap::new();
            rename_term(
                &k,
                Encoding::Utf8,
                terms.0,
                terms.1,
                RdfXml::Edit,
                &mut changes,
            )
            .unwrap();
            changes.into_values().flatten().collect::<Vec<_>>()
        } else {
            let at = a.position(Encoding::Utf8, text.find(needle).unwrap() as u32);
            let scope = PrefixScope {
                file: None,
                file_of: &mut |_| None,
            };
            let edit = rename(&a, &k, Encoding::Utf8, at, new_name, scope, RdfXml::Edit).unwrap();
            edit.changes.unwrap().into_values().flatten().collect()
        };
        crate::features::refactor::apply(&a, Encoding::Utf8, &edits)
    }

    /// Of two touching tokens, the one that starts at the cursor is
    /// renamed; the one that ends there only when no other starts there.
    #[test]
    fn a_rename_between_touching_tokens_takes_the_one_that_starts_there() {
        let text = "<urn:s><urn:p><urn:o> .";
        assert_eq!(
            renamed(text, "<urn:p>", "urn:changed", ("", "")),
            "<urn:s><urn:changed><urn:o> ."
        );
        assert_eq!(
            renamed(text, " .", "urn:changed", ("", "")),
            "<urn:s><urn:p><urn:changed> ."
        );
        // A prefixed name before an IRI it touches (`mf:include<a.ttl>`).
        let text = "@prefix mf: <urn:mf#> .\n<urn:s> mf:include<urn:a> .";
        assert_eq!(
            renamed(text, "<urn:a>", "urn:changed", ("", "")),
            "@prefix mf: <urn:mf#> .\n<urn:s> mf:include<urn:changed> ."
        );
    }

    /// Each rename keeps every triple but the renamed term: the names it
    /// writes stay apart from their neighbours.
    #[test]
    fn a_rename_keeps_every_other_token() {
        let cases = [
            (
                "@prefix:<http://e/> . :s :p :o .",
                (":s", "ex", ("", "")),
                "@prefix ex:<http://e/> . ex:s ex:p ex:o .",
            ),
            (
                "@prefix ex: <http://e/> .\nex:s ex:p (1ex:b) .",
                ("ex:s", "e5", ("", "")),
                "@prefix e5: <http://e/> .\ne5:s e5:p (1 e5:b) .",
            ),
            (
                "@prefix ex: <http://e/> .\nex:s ex:p ( ex:-1 ) .",
                ("", "", ("http://e/", "http://e/a")),
                "@prefix ex: <http://e/> .\nex:s ex:p ( ex:a -1 ) .",
            ),
            // The uses before the declaration are not its: they stay undeclared.
            (
                "ex:a ex:b ex:c .PREFIX ex: <http://e/>\nex:s ex:p ex:o .",
                ("ex: <", "e5", ("", "")),
                "ex:a ex:b ex:c .PREFIX e5: <http://e/>\ne5:s e5:p e5:o .",
            ),
            // `e:` would be shorter, but it is declared only after the use.
            (
                "@prefix ex: <http://e/> .\nex:x ex:p 1 .\n@prefix e: <http://e/> .\ne:x ex:p 2 .",
                ("", "", ("http://e/x", "http://e/z")),
                "@prefix ex: <http://e/> .\nex:z ex:p 1 .\n@prefix e: <http://e/> .\ne:z ex:p 2 .",
            ),
        ];
        for (text, (needle, new_name, terms), want) in cases {
            let out = renamed(text, needle, new_name, terms);
            assert_eq!(out, want);
            assert_eq!(graph(&out), graph(want));
        }
    }

    /// A rename lexes a document built without its tokens into a temporary,
    /// so they do not stay in memory after it.
    #[test]
    fn a_rename_keeps_no_tokens_of_a_document_built_without_them() {
        let text = "@prefix ex: <http://e/> .\nex:s ex:p ex:o .\n";
        let doc = |uri: &str, keep| Arc::new(Analysis::new(uri.into(), text, Arc::default(), keep));
        let (open, closed) = (doc("file:///w/a.ttl", true), doc("file:///w/b.ttl", false));
        assert!(!closed.has_tokens());
        let mut k = Knowledge::default();
        k.set("file:///w/a.ttl", Source::Open, open.clone());
        k.set("file:///w/b.ttl", Source::Disk, closed.clone());
        let at = open.position(Encoding::Utf8, text.find("ex:s").unwrap() as u32 + 3);
        let scope = PrefixScope {
            file: None,
            file_of: &mut |_| None,
        };
        let edit = rename(&open, &k, Encoding::Utf8, at, "t", scope, RdfXml::Edit).unwrap();
        assert_eq!(edit.changes.unwrap().len(), 2);
        assert!(!closed.has_tokens());
    }

    /// A use whose text is not at its span ([`Form::Anchor`]) is never
    /// written over: a rename from elsewhere leaves it, and none starts at it.
    #[test]
    fn an_anchored_use_is_never_renamed() {
        let text = "@prefix ex: <http://example.org/> .\nex:s ex:p <http://example.org/o> .\n";
        let at = |a: &Analysis, needle: &str| {
            a.position(
                Encoding::Utf8,
                (text.find(needle).unwrap() + needle.len() - 1) as u32,
            )
        };
        let open = Arc::new(Analysis::new(
            "file:///w/a.ttl".into(),
            text,
            Arc::default(),
            true,
        ));
        let renamed = |other: Arc<Analysis>| -> Vec<String> {
            let mut k = Knowledge::default();
            k.set("file:///w/a.ttl", Source::Open, open.clone());
            k.set("file:///w/b.ttl", Source::Disk, other);
            let scope = PrefixScope {
                file: None,
                file_of: &mut |_| None,
            };
            let at = at(&open, "ex:s");
            let edit = rename(&open, &k, Encoding::Utf8, at, "t", scope, RdfXml::Edit).unwrap();
            let mut uris: Vec<String> = edit
                .changes
                .unwrap()
                .into_keys()
                .map(|u| u.to_string())
                .collect();
            uris.sort();
            uris
        };
        let written = Arc::new(Analysis::new(
            "file:///w/b.ttl".into(),
            text,
            Arc::default(),
            true,
        ));
        assert_eq!(renamed(written), ["file:///w/a.ttl", "file:///w/b.ttl"]);
        let anchored = Arc::new(Analysis::anchored("file:///w/b.ttl", text, Syntax::Turtle));
        assert_eq!(renamed(anchored), ["file:///w/a.ttl"]);
        // An RDF/XML document is edited from its own text instead, which
        // here is no XML: nothing starts there, edits on or off, and with
        // edits on, the syntax error says why
        // (`a_term_an_rdfxml_document_uses_is_renamed_there_too`).
        for syntax in [Syntax::Turtle, Syntax::RdfXml] {
            let anchored = Arc::new(Analysis::anchored("file:///w/b.ttl", text, syntax));
            for needle in ["ex:s", "ex:p", "example.org/o"] {
                for rdfxml in [RdfXml::Edit, RdfXml::Refuse] {
                    let at = at(&anchored, needle);
                    let got = prepare_rename(&anchored, Encoding::Utf8, at, rdfxml);
                    if syntax == Syntax::RdfXml && rdfxml == RdfXml::Edit {
                        let err = got.unwrap_err();
                        assert!(
                            err.starts_with(&format!(
                                "can't rename in {}: line 1: the document has a syntax error",
                                shown("file:///w/b.ttl")
                            )),
                            "{needle}: {err}"
                        );
                    } else {
                        assert_eq!(got.unwrap(), None, "{syntax:?} {needle}");
                    }
                }
            }
        }
        for needle in ["ex:s", "ex:p", "example.org/o"] {
            let got =
                prepare_rename(&open, Encoding::Utf8, at(&open, needle), RdfXml::Edit).unwrap();
            assert!(got.is_some(), "{needle}");
        }
    }

    use crate::features::rdfxml_fixture;

    const OWL_URI: &str = "file:///w/onto.owl";

    /// `name` in the folder `/w` (`C:\w` on Windows): its path, and its URI
    /// as the workspace makes it. A URI with no drive is no path on Windows.
    fn in_w(name: &str) -> (std::path::PathBuf, String) {
        let path = std::path::Path::new(if cfg!(windows) { "C:\\w" } else { "/w" }).join(name);
        let uri = crate::workspace::path_to_uri(&path).unwrap();
        (path, uri)
    }

    fn turtle_doc(uri: &str, text: &str) -> Arc<Analysis> {
        Arc::new(Analysis::new(uri.into(), text, Arc::default(), true))
    }

    /// The offset of the first `needle` in `text`, plus `plus`.
    fn offset_of(text: &str, needle: &str, plus: usize) -> u32 {
        (text.find(needle).unwrap_or_else(|| panic!("{needle}")) + plus) as u32
    }

    /// With RDF/XML edits off (`rename.rdfXml`), a term that a workspace
    /// RDF/XML document uses, in any form, is renamed nowhere, and the
    /// message names that document. An import in RDF/XML neither refuses
    /// nor is edited, edits on or off.
    #[test]
    fn a_term_an_rdfxml_document_uses_is_not_renamed_with_rdfxml_edits_off() {
        let text = "@prefix ex: <http://example.org/> .\nex:a ex:p ex:zz .\n";
        let ttl = turtle_doc("file:///w/a.ttl", text);
        let at = ttl.position(Encoding::Utf8, offset_of(text, "ex:a", 3));
        // The message names the document by its path.
        let (owl_path, owl_uri) = in_w("onto.owl");
        let owl_shown = owl_path.display().to_string();
        let owls = [
            ("read", Arc::new(rdfxml_fixture::read(&owl_uri))),
            (
                "written",
                Arc::new(rdfxml_fixture::written(&owl_uri, rdfxml_fixture::TURTLE)),
            ),
        ];
        for (how, owl) in owls {
            assert!(
                owl.refs_of("http://example.org/a").next().is_some(),
                "{how}"
            );
            let mut k = Knowledge::default();
            k.set("file:///w/a.ttl", Source::Open, ttl.clone());
            k.set(&owl_uri, Source::Disk, owl.clone());
            let err = rename(
                &ttl,
                &k,
                Encoding::Utf8,
                at,
                "z",
                PrefixScope {
                    file: None,
                    file_of: &mut |_| None,
                },
                RdfXml::Refuse,
            )
            .unwrap_err();
            assert_eq!(
                err,
                format!("can't rename in {owl_shown}: an RDF/XML document is not edited"),
                "{how}"
            );
            // Nothing is added to the changes a caller already holds.
            let mut changes = HashMap::new();
            let old = "http://example.org/a";
            let refused = rename_term(
                &k,
                Encoding::Utf8,
                old,
                "http://example.org/z",
                RdfXml::Refuse,
                &mut changes,
            );
            assert!(refused.unwrap_err().contains(&owl_shown), "{how}");
            assert!(changes.is_empty(), "{how}");
            // A term it does not use is renamed as before.
            let at_p = ttl.position(Encoding::Utf8, offset_of(text, "ex:zz", 3));
            let edit = rename(
                &ttl,
                &k,
                Encoding::Utf8,
                at_p,
                "c",
                PrefixScope {
                    file: None,
                    file_of: &mut |_| None,
                },
                RdfXml::Refuse,
            )
            .unwrap();
            let uris: Vec<String> = edit
                .changes
                .unwrap()
                .keys()
                .map(|u| u.to_string())
                .collect();
            assert_eq!(uris, ["file:///w/a.ttl"], "{how}");

            // An import is never edited, so it does not refuse either.
            let mut k = Knowledge::default();
            k.set("file:///w/a.ttl", Source::Open, ttl.clone());
            k.add_external("http://example.org/onto", owl);
            let edit = rename(
                &ttl,
                &k,
                Encoding::Utf8,
                at,
                "z",
                PrefixScope {
                    file: None,
                    file_of: &mut |_| None,
                },
                RdfXml::Refuse,
            )
            .unwrap();
            let uris: Vec<String> = edit
                .changes
                .unwrap()
                .keys()
                .map(|u| u.to_string())
                .collect();
            assert_eq!(uris, ["file:///w/a.ttl"], "{how}");
        }
    }

    /// The IRIs `n` names: itself, a literal's datatype, a triple term's.
    fn iris_of(n: &Node, out: &mut Vec<Iri>) {
        match n {
            Node::Iri(i) => out.push(*i),
            Node::Literal { datatype, .. } => out.push(*datatype),
            Node::Triple(t) => {
                iris_of(&t.0, out);
                out.push(t.1);
                iris_of(&t.2, out);
            }
            Node::Blank(_) => {}
        }
    }

    /// The names and values an entity reference expands to share its span
    /// and have no reference of their own, but are in the triples: a Turtle
    /// document's rename of such an IRI is refused all the same, with edits
    /// on (an entity's declaration is not edited) or off.
    #[test]
    fn a_term_an_rdfxml_entity_uses_is_not_renamed() {
        let text = "@prefix ex: <urn:ex:> .\nex:a ex:q <urn:ex:target> .\n";
        let ttl = turtle_doc("file:///w/a.ttl", text);
        let (owl_path, owl_uri) = in_w("onto.owl");
        let owl_text = "<!DOCTYPE r [<!ENTITY m \"<e:p rdf:resource='urn:ex:target'/>\">]>\n\
            <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:e=\"urn:ex:\">\n\
            <rdf:Description rdf:about=\"urn:ex:s\">&m;</rdf:Description>\n\
            </rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            owl_text,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        assert!(owl.parsed.errors.is_empty(), "{:?}", owl.parsed.errors);
        let target = "urn:ex:target";
        let mut named = Vec::new();
        for t in &owl.parsed.triples {
            iris_of(&t.o, &mut named);
        }
        assert!(named.iter().any(|i| *i == target), "{named:?}");
        let mut k = Knowledge::default();
        k.set("file:///w/a.ttl", Source::Open, ttl.clone());
        k.set(&owl_uri, Source::Disk, owl);
        let at = ttl.position(Encoding::Utf8, offset_of(text, "target", 0));
        let owl_shown = owl_path.display().to_string();
        for (rdfxml, want) in [
            (
                RdfXml::Refuse,
                format!("can't rename in {owl_shown}: an RDF/XML document is not edited"),
            ),
            (
                RdfXml::Edit,
                format!(
                    "can't rename in {owl_shown}: line 3: the IRI is read from an entity's replacement text: editing the declaration would change every use of the entity"
                ),
            ),
        ] {
            let scope = PrefixScope {
                file: None,
                file_of: &mut |_| None,
            };
            let err = rename(&ttl, &k, Encoding::Utf8, at, "z", scope, rdfxml).unwrap_err();
            assert_eq!(err, want);
        }
    }

    /// With RDF/XML edits off, every IRI in a workspace RDF/XML document's
    /// triples refuses a rename of it, whatever production gave it:
    /// `rdf:li`, `rdf:ID` against `xml:base`, a typed node element, the
    /// collection, resource and literal parse types, reification, a triple
    /// term, datatypes, and the vocabulary these imply (`rdf:type`,
    /// `rdf:first`, `xsd:string`). With edits on, those a production
    /// implies and those read from an entity still do, and the others are
    /// renamed there.
    #[test]
    fn every_iri_an_rdfxml_document_says_refuses_a_rename() {
        let (_, owl_uri) = in_w("onto.owl");
        let owl_text = "<!DOCTYPE r [<!ENTITY m \"<e:in rdf:resource='urn:ex:inner'/>\">\
            <!ENTITY q \"<rdf:Description rdf:about='urn:ex:qs'><e:qp rdf:resource='urn:ex:qo'/></rdf:Description>\">]>\n\
            <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:e=\"urn:ex:\"\n\
            \x20   xml:base=\"http://example.org/base/\" rdf:version=\"1.2\">\n\
            <e:T rdf:about=\"s\" e:attr=\"v\">\n\
            \x20 <e:p rdf:ID=\"st\" rdf:resource=\"o\"/>\n\
            \x20 <e:list rdf:parseType=\"Collection\"><e:Item rdf:about=\"i1\"/></e:list>\n\
            \x20 <e:res rdf:parseType=\"Resource\"><e:q xml:lang=\"en\">x</e:q></e:res>\n\
            \x20 <e:xml rdf:parseType=\"Literal\"><b>y</b></e:xml>\n\
            \x20 <e:n rdf:datatype=\"http://www.w3.org/2001/XMLSchema#integer\">1</e:n>\n\
            \x20 &m;\n\
            \x20 <e:quotes rdf:parseType=\"Triple\">&q;</e:quotes>\n\
            </e:T>\n\
            <rdf:Seq rdf:about=\"seq\"><rdf:li>a</rdf:li></rdf:Seq>\n\
            </rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            owl_text,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        assert!(owl.parsed.errors.is_empty(), "{:?}", owl.parsed.errors);
        let mut iris = Vec::new();
        for t in &owl.parsed.triples {
            iris_of(&t.s, &mut iris);
            iris.push(t.p);
            iris_of(&t.o, &mut iris);
        }
        iris.sort();
        iris.dedup();
        for want in [
            "http://example.org/base/s",
            "http://example.org/base/#st",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#_1",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#first",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#Statement",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#XMLLiteral",
            "http://www.w3.org/2001/XMLSchema#string",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#langString",
            "urn:ex:inner",
            // Only in a triple term.
            "urn:ex:qo",
        ] {
            assert!(iris.iter().any(|i| *i == want), "{want}: {iris:?}");
        }
        // Read from an entity, after the reference that stands for it.
        for gone in ["urn:ex:inner", "urn:ex:qo"] {
            assert!(owl.refs_of(gone).next().is_none(), "{gone}");
        }
        let mut k = Knowledge::default();
        k.set(&owl_uri, Source::Disk, owl);
        let mut edited = Vec::new();
        for iri in iris {
            let renamed = format!("{iri}x");
            let mut changes = HashMap::new();
            let got = rename_term(
                &k,
                Encoding::Utf8,
                &iri,
                &renamed,
                RdfXml::Refuse,
                &mut changes,
            );
            assert!(got.is_err_and(|e| e.contains("onto.owl")), "{iri}");
            assert!(changes.is_empty());
            let got = rename_term(
                &k,
                Encoding::Utf8,
                &iri,
                &renamed,
                RdfXml::Edit,
                &mut changes,
            );
            match got {
                Ok(()) => edited.push(iri.to_string()),
                Err(e) => {
                    assert!(e.contains("onto.owl: line "), "{iri}: {e}");
                    assert!(changes.is_empty(), "{iri}");
                }
            }
        }
        edited.sort();
        assert_eq!(
            edited,
            [
                "http://example.org/base/#st",
                "http://example.org/base/i1",
                "http://example.org/base/o",
                "http://example.org/base/s",
                "http://example.org/base/seq",
                "http://www.w3.org/1999/02/22-rdf-syntax-ns#Seq",
                "http://www.w3.org/2001/XMLSchema#integer",
                "urn:ex:Item",
                "urn:ex:T",
                "urn:ex:attr",
                "urn:ex:list",
                "urn:ex:n",
                "urn:ex:p",
                "urn:ex:q",
                "urn:ex:quotes",
                "urn:ex:res",
                "urn:ex:xml",
            ]
        );
    }

    /// With RDF/XML edits off, no rename starts in an RDF/XML document,
    /// whatever the form of the reference or prefix under the cursor:
    /// prepare-rename offers nothing and a rename sent anyway is refused,
    /// editing no other document. With edits on, a document whose text is
    /// not RDF/XML (Turtle's, called RDF/XML) refuses with its syntax error.
    #[test]
    fn nothing_is_renamed_from_inside_rdfxml_with_rdfxml_edits_off() {
        let ttl = turtle_doc(
            "file:///w/a.ttl",
            "@prefix ex: <http://example.org/> .\nex:a ex:p ex:b .\n",
        );
        let cases = [
            (rdfxml_fixture::read(OWL_URI), rdfxml_fixture::TEXT),
            (
                rdfxml_fixture::written(OWL_URI, rdfxml_fixture::TURTLE),
                rdfxml_fixture::TURTLE,
            ),
        ];
        for (owl, text) in cases {
            let owl = Arc::new(owl);
            // The knowledge with the document, and one without it (the
            // refusal is the document's own, not its uses').
            let mut without = Knowledge::default();
            without.set("file:///w/a.ttl", Source::Open, ttl.clone());
            let mut k = Knowledge::default();
            k.set("file:///w/a.ttl", Source::Open, ttl.clone());
            k.set(OWL_URI, Source::Open, owl.clone());
            // Every reference, and every prefix declaration and use.
            let mut offsets: Vec<u32> = owl.parsed.refs.iter().map(|r| r.span.start + 1).collect();
            offsets.extend(owl.parsed.prefixes.iter().map(|p| p.name_span.start));
            offsets.extend(owl.parsed.prefix_uses.iter().map(|u| u.span.start));
            assert!(offsets.len() > 5, "{text}");
            let written = text == rdfxml_fixture::TURTLE;
            for offset in offsets {
                let at = owl.position(Encoding::Utf8, offset);
                let got = prepare_rename(&owl, Encoding::Utf8, at, RdfXml::Refuse).unwrap();
                assert_eq!(got, None, "{offset} in {text}");
                // Turtle text is no XML: a syntax error refuses it there.
                let broken = format!(
                    "can't rename in {}: line 1: the document has a syntax error",
                    shown("file:///w/onto.owl")
                );
                if written {
                    let got = prepare_rename(&owl, Encoding::Utf8, at, RdfXml::Edit).unwrap_err();
                    assert!(got.starts_with(&broken), "{offset} in {text}: {got}");
                }
                for k in [&k, &without] {
                    let err = rename(
                        &owl,
                        k,
                        Encoding::Utf8,
                        at,
                        "z",
                        PrefixScope {
                            file: None,
                            file_of: &mut |_| None,
                        },
                        RdfXml::Refuse,
                    )
                    .unwrap_err();
                    assert!(err.contains("/w/onto.owl"), "{offset}: {err}");
                    if written {
                        let scope = PrefixScope {
                            file: None,
                            file_of: &mut |_| None,
                        };
                        let err = rename(&owl, k, Encoding::Utf8, at, "z", scope, RdfXml::Edit);
                        let err = err.unwrap_err();
                        assert!(err.starts_with(&broken), "{offset}: {err}");
                    }
                }
            }
        }
    }

    /// A prefix renamed in the prefixes.ttl that serves the folder is not
    /// renamed in an RDF/XML document there, though its parse uses it, nor
    /// in an OWL Functional document that writes it: their prefixes are
    /// their own.
    #[test]
    fn a_shared_prefix_is_not_renamed_in_rdfxml_or_owl() {
        // The folder's prefixes.ttl is matched by path.
        let (prefixes_path, prefixes_uri) = in_w("prefixes.ttl");
        let (_, a_uri) = in_w("a.ttl");
        let decl = "@prefix ex: <http://example.org/> .\n";
        let prefixes = turtle_doc(&prefixes_uri, decl);
        let external: Arc<PrefixMap> = Arc::new(PrefixMap::from_iter([(
            "ex".to_string(),
            "http://example.org/".to_string(),
        )]));
        let body = "ex:a ex:p ex:b .\n";
        let ttl = Arc::new(Analysis::new(a_uri.clone(), body, external.clone(), true));
        let owl = Arc::new(rdfxml_fixture::written_with(OWL_URI, body, external));
        assert!(owl.parsed.prefix_uses.iter().any(|u| u.name == "ex"));
        let mut k = Knowledge::default();
        k.set(&prefixes_uri, Source::Open, prefixes.clone());
        k.set(&a_uri, Source::Open, ttl);
        k.set(OWL_URI, Source::Disk, owl);
        let (_, ofn_uri) = in_w("onto.ofn");
        k.set(&ofn_uri, Source::Disk, turtle_doc(&ofn_uri, OFN));
        let mut file_of = |_: &str| Some(prefixes_path.clone());
        let scope = PrefixScope {
            file: Some(prefixes.clone()),
            file_of: &mut file_of,
        };
        let at = prefixes.position(Encoding::Utf8, offset_of(decl, "ex:", 0));
        let edit = rename(&prefixes, &k, Encoding::Utf8, at, "e2", scope, RdfXml::Edit).unwrap();
        let mut uris: Vec<String> = edit
            .changes
            .unwrap()
            .keys()
            .map(|u| u.to_string())
            .collect();
        uris.sort();
        assert_eq!(uris, [a_uri, prefixes_uri]);
    }

    /// A4-06: a shared rename checks the new name in every file the
    /// prefixes.ttl serves, those that do not use the prefix too: the time
    /// grows with the files, no faster.
    #[test]
    fn a_shared_prefix_rename_scales_with_the_files_that_use_the_name() {
        let (prefixes_path, prefixes_uri) = in_w("prefixes.ttl");
        let decl = "@prefix ex: <http://example.org/> .\n";
        let prefixes = turtle_doc(&prefixes_uri, decl);
        let external: Arc<PrefixMap> = Arc::new(PrefixMap::from_iter([(
            "ex".to_string(),
            "http://example.org/".to_string(),
        )]));
        let body: String = (0..20)
            .map(|i| format!("ex:s{i} ex:p ex:o{i} .\n"))
            .collect();
        let workspace = |n: usize| {
            let mut k = Knowledge::default();
            k.set(&prefixes_uri, Source::Open, prefixes.clone());
            for i in 0..n {
                let uri = in_w(&format!("f{i}.ttl")).1;
                let d = Analysis::new(uri.clone(), &body, external.clone(), true);
                k.set(&uri, Source::Disk, Arc::new(d));
            }
            (n, k)
        };
        let at = prefixes.position(Encoding::Utf8, offset_of(decl, "ex:", 0));
        let steps = |(n, k): &(usize, Knowledge)| {
            let mut file_of = |_: &str| Some(prefixes_path.clone());
            let scope = PrefixScope {
                file: Some(prefixes.clone()),
                file_of: &mut file_of,
            };
            WALKED.with(|w| w.set(0));
            let edit = rename(&prefixes, k, Encoding::Utf8, at, "eg", scope, RdfXml::Edit);
            assert_eq!(edit.unwrap().changes.unwrap().len(), n + 1);
            WALKED.with(|w| w.get())
        };
        let (small, large) = (steps(&workspace(150)), steps(&workspace(300)));
        eprintln!("shared prefix: 150 files took {small} steps, 300 took {large}");
        assert!(
            large * 100 <= small * 205,
            "150 files took {small} steps, 300 took {large}"
        );
    }

    /// A shared rename renames the prefixed names of a statement that error
    /// recovery skipped, which record no uses: in a file that uses the
    /// prefix nowhere else too.
    #[test]
    fn a_shared_rename_renames_the_uses_in_a_statement_under_repair() {
        let (prefixes_path, prefixes_uri) = in_w("prefixes.ttl");
        let decl = "@prefix ex: <http://example.org/> .\n";
        let prefixes = turtle_doc(&prefixes_uri, decl);
        let external: Arc<PrefixMap> = Arc::new(PrefixMap::from_iter([(
            "ex".to_string(),
            "http://example.org/".to_string(),
        )]));
        let mut k = Knowledge::default();
        k.set(&prefixes_uri, Source::Open, prefixes.clone());
        let docs = [
            ("a.ttl", "ex:a ex:p ex:b ) ex:c .\nex:d ex:p ex:e .\n"),
            ("b.ttl", ") ex:f ex:p ex:g .\n"),
        ];
        let docs = docs.map(|(name, text)| {
            let uri = in_w(name).1;
            let d = Arc::new(Analysis::new(uri.clone(), text, external.clone(), true));
            k.set(&uri, Source::Disk, d.clone());
            d
        });
        assert!(docs[1].parsed.prefix_uses.is_empty());
        let mut file_of = |_: &str| Some(prefixes_path.clone());
        let scope = PrefixScope {
            file: Some(prefixes.clone()),
            file_of: &mut file_of,
        };
        let at = prefixes.position(Encoding::Utf8, offset_of(decl, "ex:", 0));
        let edit = rename(&prefixes, &k, Encoding::Utf8, at, "e2", scope, RdfXml::Edit).unwrap();
        for d in &docs {
            assert_eq!(edited(d, &edit), d.text.replace("ex:", "e2:"), "{}", d.uri);
        }
    }

    /// A document the folder's prefixes.ttl serves takes the prefix from
    /// there up to its own declaration, though its analysis is older than
    /// the prefixes.ttl (made with no outside prefixes): it is renamed, and
    /// it refuses a new name it declares before a use.
    #[test]
    fn a_shared_rename_reaches_a_document_analysed_before_the_prefixes_ttl() {
        let (prefixes_path, prefixes_uri) = in_w("prefixes.ttl");
        let decl = "@prefix ex: <http://example.org/> .\n";
        let prefixes = turtle_doc(&prefixes_uri, decl);
        let (_, d_uri) = in_w("d.ttl");
        let text =
            "@prefix zz: <urn:z:> .\nex:i ex:p zz:j .\n@prefix ex: <urn:x:> .\nex:k ex:p zz:j .\n";
        let d = turtle_doc(&d_uri, text);
        let mut k = Knowledge::default();
        k.set(&prefixes_uri, Source::Open, prefixes.clone());
        k.set(&d_uri, Source::Disk, d.clone());
        let renamed = |name: &str| {
            let mut file_of = |_: &str| Some(prefixes_path.clone());
            let scope = PrefixScope {
                file: Some(prefixes.clone()),
                file_of: &mut file_of,
            };
            let at = prefixes.position(Encoding::Utf8, offset_of(decl, "ex:", 0));
            rename(&prefixes, &k, Encoding::Utf8, at, name, scope, RdfXml::Edit)
        };
        let edit = renamed("e2").unwrap();
        assert_eq!(
            edited(&d, &edit),
            text.replacen("ex:i ex:p", "e2:i e2:p", 1)
        );
        let err = renamed("zz").unwrap_err();
        assert!(err.contains("'zz:' is already declared"), "{err}");
    }

    /// [`rename`] at `at` in `a`, RDF/XML edits on, no prefixes.ttl.
    fn renamed_at(
        a: &Analysis,
        k: &Knowledge,
        at: Position,
        name: &str,
    ) -> Result<WorkspaceEdit, String> {
        let scope = PrefixScope {
            file: None,
            file_of: &mut |_| None,
        };
        rename(a, k, Encoding::Utf8, at, name, scope, RdfXml::Edit)
    }

    /// The text of `a` with the edits of `edit` for it applied.
    fn edited(a: &Analysis, edit: &WorkspaceEdit) -> String {
        let uri = uri(&a.uri).unwrap();
        let edits = edit
            .changes
            .as_ref()
            .unwrap()
            .get(&uri)
            .cloned()
            .unwrap_or_default();
        crate::features::refactor::apply(a, Encoding::Utf8, &edits)
    }

    /// The sorted triples of RDF/XML `text`, with `from` read as `to`.
    fn rdfxml_graph(text: &str, base: &str, from: &str, to: &str) -> Vec<String> {
        let p = crate::rdfxml::parse(text, Some(base));
        assert!(p.errors.is_empty(), "{text}: {:?}", p.errors);
        let mut g: Vec<String> = p
            .triples
            .iter()
            .map(|t| {
                let name = |i: Iri| {
                    if i == from {
                        to.to_string()
                    } else {
                        i.to_string()
                    }
                };
                let node = |n: &Node| match n {
                    Node::Iri(i) => name(*i),
                    Node::Literal {
                        value, datatype, ..
                    } => format!("{value:?}^^{}", name(*datatype)),
                    n => format!("{n:?}"),
                };
                format!("{} {} {}", node(&t.s), name(t.p), node(&t.o))
            })
            .collect();
        g.sort();
        g
    }

    /// A `.ttl` and an `.owl` that share IRIs: a rename from either side
    /// edits both, the `.owl` at each use in its own form (a value, a typed
    /// node element's two tags), and the `.owl` then says what it said with
    /// the new IRI. A document whose text is not the RDF/XML of its parse
    /// refuses, naming its file and line.
    #[test]
    fn a_term_an_rdfxml_document_uses_is_renamed_there_too() {
        let text = "@prefix ex: <http://example.org/> .\nex:a a ex:A ; ex:p ex:zz .\n";
        let (_, a_uri) = in_w("a.ttl");
        let ttl = turtle_doc(&a_uri, text);
        let (owl_path, owl_uri) = in_w("onto.owl");
        let owl = Arc::new(rdfxml_fixture::read(&owl_uri));
        let mut k = Knowledge::default();
        k.set(&a_uri, Source::Open, ttl.clone());
        k.set(&owl_uri, Source::Disk, owl.clone());
        // From the Turtle side: `ex:a` is an rdf:about value there.
        let at = ttl.position(Encoding::Utf8, offset_of(text, "ex:a", 3));
        let edit = renamed_at(&ttl, &k, at, "z").unwrap();
        assert_eq!(edited(&ttl, &edit), text.replace("ex:a a", "ex:z a"));
        let after = edited(&owl, &edit);
        let tx = rdfxml_fixture::TEXT;
        assert_eq!(after, tx.replace("example.org/a\"", "example.org/z\""));
        let (from, to) = ("http://example.org/a", "http://example.org/z");
        assert_eq!(
            rdfxml_graph(&after, &owl_uri, to, to),
            rdfxml_graph(tx, &owl_uri, from, to)
        );
        // From the RDF/XML side, at the typed node element `ex:A`.
        let at = owl.position(Encoding::Utf8, offset_of(tx, "<ex:A", 2));
        let got = prepare_rename(&owl, Encoding::Utf8, at, RdfXml::Edit).unwrap();
        let Some(PrepareRenameResponse::Range(r)) = got else {
            panic!("{got:?}")
        };
        assert_eq!(
            r,
            owl.range(
                Encoding::Utf8,
                Span::new(offset_of(tx, "ex:A rdf", 0), offset_of(tx, "ex:A rdf", 4))
            )
        );
        for name in [
            "B",
            "ex:B",
            "<http://example.org/B>",
            "http://example.org/B",
        ] {
            let edit = renamed_at(&owl, &k, at, name).unwrap();
            assert_eq!(edited(&ttl, &edit), text.replace("ex:A", "ex:B"), "{name}");
            let after = edited(&owl, &edit);
            assert_eq!(
                after,
                tx.replace("<ex:A", "<ex:B")
                    .replace("</ex:A>", "</ex:B>")
                    .replace("example.org/A\"", "example.org/B\""),
                "{name}"
            );
            let (from, to) = ("http://example.org/A", "http://example.org/B");
            assert_eq!(
                rdfxml_graph(&after, &owl_uri, to, to),
                rdfxml_graph(tx, &owl_uri, from, to)
            );
        }
        // A use the document cannot be rewritten for refuses it all, and the
        // message names the file, the line and the reason.
        let err = renamed_at(&owl, &k, at, "<http://example.com/B>").unwrap_err();
        assert_eq!(
            err,
            format!(
                "can't rename in {}: line 9: no prefix in scope at ex:A is bound to <http://example.com/>, the namespace of <http://example.com/B>, and a rename adds no xmlns declaration",
                owl_path.display()
            )
        );
        // A text that is not its parse's.
        let written = Arc::new(rdfxml_fixture::written(&owl_uri, rdfxml_fixture::TURTLE));
        k.set(&owl_uri, Source::Disk, written);
        let at = ttl.position(Encoding::Utf8, offset_of(text, "ex:a", 3));
        let err = renamed_at(&ttl, &k, at, "z").unwrap_err();
        let want = format!(
            "can't rename in {}: line 1: the document has a syntax error",
            owl_path.display()
        );
        assert!(err.starts_with(&want), "{err}");
    }

    /// A workspace RDF/XML document with a syntax error whose text names
    /// the IRI blocks the rename, though the grammar reads no use of it
    /// there (an element after an unclosed tag reads as something else):
    /// from Turtle, from inside it, and with RDF/XML edits off.
    #[test]
    fn a_broken_rdfxml_document_that_names_the_iri_blocks_the_rename() {
        let text = "@prefix ex: <http://example.org/> .\nex:s ex:p ex:A .\n";
        let (_, a_uri) = in_w("a.ttl");
        let ttl = turtle_doc(&a_uri, text);
        let (owl_path, owl_uri) = in_w("b.owl");
        let tx = "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <rdf:Description rdf:about=\"http://example.org/s\">\n  <rdf:Description rdf:about=\"http://example.org/A\"/>\n</rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            tx,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        assert!(!owl.parsed.errors.is_empty());
        let mut k = Knowledge::default();
        k.set(&a_uri, Source::Open, ttl.clone());
        k.set(&owl_uri, Source::Disk, owl.clone());
        let at = ttl.position(Encoding::Utf8, offset_of(text, "ex:A", 3));
        let err = renamed_at(&ttl, &k, at, "ex:Z").unwrap_err();
        let want = format!(
            "can't rename in {}: line 3: the document has a syntax error (",
            owl_path.display()
        );
        assert!(err.starts_with(&want), "{err}");
        let scope = PrefixScope {
            file: None,
            file_of: &mut |_| None,
        };
        assert_eq!(
            rename(&ttl, &k, Encoding::Utf8, at, "ex:Z", scope, RdfXml::Refuse).unwrap_err(),
            not_edited(&owl)
        );
        // Started inside, on the use the grammar no longer reads.
        let inside = owl.position(Encoding::Utf8, offset_of(tx, "example.org/A", 3));
        assert_eq!(
            prepare_rename(&owl, Encoding::Utf8, inside, RdfXml::Edit).unwrap_err(),
            err
        );
        assert_eq!(renamed_at(&owl, &k, inside, "Z").unwrap_err(), err);
        // An IRI its text does not name: renamed.
        let at = ttl.position(Encoding::Utf8, offset_of(text, "ex:p", 3));
        let edit = renamed_at(&ttl, &k, at, "q").unwrap();
        assert_eq!(edited(&ttl, &edit), text.replace("ex:p", "ex:q"));
    }

    /// A rename that every new name would see refused gives its reason at
    /// prepareRename, in the words rename uses: `rdf:type` written as an
    /// element and as an attribute.
    #[test]
    fn prepare_rename_refuses_as_rename_would() {
        let (owl_path, owl_uri) = in_w("t.owl");
        let tx = "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <rdf:Description rdf:about=\"http://example.org/a\">\n    <rdf:type rdf:resource=\"http://example.org/B\"/>\n    <ex:p rdf:nodeID=\"b\" rdf:type=\"http://example.org/B\"/>\n  </rdf:Description>\n</rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            tx,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        let mut k = Knowledge::default();
        k.set(&owl_uri, Source::Open, owl.clone());
        let want = format!(
            "can't rename in {}: line 5: the attribute rdf:type is RDF/XML syntax: it cannot be written for another IRI",
            owl_path.display()
        );
        for needle in ["<rdf:type", "rdf:type="] {
            let at = owl.position(Encoding::Utf8, offset_of(tx, needle, 3));
            let got = prepare_rename(&owl, Encoding::Utf8, at, RdfXml::Edit).unwrap_err();
            assert_eq!(got, want, "{needle}");
            let got = renamed_at(&owl, &k, at, "<http://example.org/kind>").unwrap_err();
            assert_eq!(got, want, "{needle}");
        }
    }

    /// An OWL/XML text given as RDF/XML (syntax `RdfXml`, which reads no
    /// triples of it: the OWL/XML frontend reads it as `OwlXml`) is no
    /// place to start a rename, though its XML would read as RDF/XML names:
    /// it would rename the term everywhere but there.
    #[test]
    fn no_rename_starts_in_an_owl_xml_file() {
        let (_, owl_uri) = in_w("onto.owl");
        let tx = "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n<Declaration><Class IRI=\"#A\"/></Declaration>\n</Ontology>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            tx,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        assert!(owl.parsed.triples.is_empty() && owl.parsed.refs.is_empty());
        let text = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<urn:ex:o> a owl:Ontology , owl:Class .\n";
        let (_, a_uri) = in_w("a.ttl");
        let mut k = Knowledge::default();
        k.set(&a_uri, Source::Open, turtle_doc(&a_uri, text));
        k.set(&owl_uri, Source::Open, owl.clone());
        for needle in ["<Ontology", "<Class", "<Declaration"] {
            let at = owl.position(Encoding::Utf8, offset_of(tx, needle, 2));
            assert_eq!(
                prepare_rename(&owl, Encoding::Utf8, at, RdfXml::Edit),
                Ok(None),
                "{needle}"
            );
            let err = renamed_at(&owl, &k, at, "Thing").unwrap_err();
            assert_eq!(err, "nothing to rename here", "{needle}");
        }
    }

    /// An OWL Functional or OWL/XML document whose triples name an IRI
    /// that none of its references names (`owl:Class`, implied by a class
    /// declaration) refuses a rename of it from a Turtle file, and the
    /// message names it, the line and why: no text there is the IRI.
    #[test]
    fn an_iri_only_the_triples_of_an_owl_document_name_is_not_renamed() {
        let text = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<urn:ex:o> a owl:Class .\n";
        let (_, a_uri) = in_w("a.ttl");
        let ttl = turtle_doc(&a_uri, text);
        let at = ttl.position(Encoding::Utf8, offset_of(text, "owl:Class", 5));
        let owl_class = Iri::intern("http://www.w3.org/2002/07/owl#Class");
        for (name, tx) in [
            (
                "onto.ofn",
                "Prefix(:=<http://example.org/>)\nOntology(<http://example.org/o>\nDeclaration(Class(:A))\n)\n",
            ),
            (
                "onto.owx",
                "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\">\n  <Declaration><Class IRI=\"http://example.org/A\"/></Declaration>\n</Ontology>\n",
            ),
        ] {
            let (path, uri) = in_w(name);
            let owl = Arc::new(Analysis::new(uri.clone(), tx, Arc::default(), true));
            assert!(
                owl.parsed.errors.is_empty(),
                "{name}: {:?}",
                owl.parsed.errors
            );
            assert!(owl.parsed.refs.iter().all(|r| r.iri != owl_class), "{name}");
            assert!(triples_name(&owl, owl_class), "{name}");
            let mut k = Knowledge::default();
            k.set(&a_uri, Source::Open, ttl.clone());
            k.set(&uri, Source::Open, owl);
            let err = renamed_at(&ttl, &k, at, "<http://example.org/Kind>").unwrap_err();
            assert_eq!(
                err,
                format!(
                    "can't rename in {}: line 3: the OWL mapping implies <{owl_class}> here, with no text of its own",
                    path.display()
                ),
                "{name}"
            );
        }
    }

    /// A rename started in RDF/XML reads the new name with the namespaces
    /// in scope at the cursor; an invalid name edits nothing; an `xmlns`
    /// declaration is no place to rename a prefix. Renaming to the
    /// placeholder that prepare-rename offers keeps the text.
    #[test]
    fn a_rename_started_in_rdfxml_reads_the_new_name_there() {
        let (_, owl_uri) = in_w("onto.owl");
        let tx = "<!DOCTYPE rdf:RDF [<!ENTITY ex \"http://example.org/\">]>\n\
            <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\" xml:base=\"http://example.org/base\">\n\
            <ex:C rdf:about=\"#a\" xmlns:o=\"http://example.com/\" xmlns=\"http://example.net/\"><ex:p rdf:resource=\"&ex;t\"/><ex:q rdf:ID=\"i\">1</ex:q><n>2</n></ex:C>\n\
            </rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            tx,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        assert!(owl.parsed.errors.is_empty(), "{:?}", owl.parsed.errors);
        let mut k = Knowledge::default();
        k.set(&owl_uri, Source::Open, owl.clone());
        let on = |needle: &str| owl.position(Encoding::Utf8, offset_of(tx, needle, 1));
        let renamed = |needle: &str, name: &str| {
            let scope = PrefixScope {
                file: None,
                file_of: &mut |_| None,
            };
            rename(
                &owl,
                &k,
                Encoding::Utf8,
                on(needle),
                name,
                scope,
                RdfXml::Edit,
            )
            .map(|e| edited(&owl, &e))
        };
        // Prefixed with a namespace in scope there, the default one too.
        assert_eq!(renamed("ex:p", "o:r").unwrap(), tx.replace("<ex:p", "<o:r"));
        assert_eq!(renamed("ex:p", ":r").unwrap(), tx.replace("<ex:p", "<r"));
        assert_eq!(renamed("ex:p", "r").unwrap(), tx.replace("<ex:p", "<ex:r"));
        // `zz` is no prefix: `zz:r` is an absolute IRI, in no namespace
        // bound there.
        assert!(
            renamed("ex:p", "zz:r")
                .unwrap_err()
                .contains("no prefix in scope at ex:p is bound to <zz:>")
        );
        assert!(
            renamed("ex:p", "a b")
                .unwrap_err()
                .contains("not a valid IRI")
        );
        // Placeholders keep the IRI: a relative value, an entity, an rdf:ID.
        for (needle, placeholder) in [
            ("#a", Some("a")),
            ("&ex;t", Some("t")),
            ("\"i\"", None),
            ("ex:p", None),
            ("<n>", None),
        ] {
            let got = prepare_rename(&owl, Encoding::Utf8, on(needle), RdfXml::Edit).unwrap();
            let (range, shown) = match got {
                Some(PrepareRenameResponse::Range(r)) => (r, None),
                Some(PrepareRenameResponse::RangeWithPlaceholder { range, placeholder }) => {
                    (range, Some(placeholder))
                }
                g => panic!("{needle}: {g:?}"),
            };
            assert_eq!(shown.as_deref(), placeholder, "{needle}");
            let start = owl.offset(Encoding::Utf8, range.start).unwrap() as usize;
            let end = owl.offset(Encoding::Utf8, range.end).unwrap() as usize;
            let name = shown.unwrap_or_else(|| tx[start..end].to_string());
            assert_eq!(renamed(needle, &name).unwrap(), tx, "{needle}");
        }
        assert_eq!(renamed("#a", "b").unwrap(), tx.replace("\"#a\"", "\"#b\""));
        assert_eq!(renamed("&ex;t", "u").unwrap(), tx.replace("&ex;t", "&ex;u"));
        assert_eq!(renamed("\"i\"", "j").unwrap(), tx.replace("\"i\"", "\"j\""));
        // A namespace declaration: no prefix rename in RDF/XML.
        let at = on("xmlns:o");
        let got = prepare_rename(&owl, Encoding::Utf8, at, RdfXml::Edit).unwrap_err();
        assert!(got.contains("namespace prefix"), "{got}");
        assert_eq!(renamed("xmlns:o", "p").unwrap_err(), got);
        // Elsewhere: nothing.
        assert_eq!(
            prepare_rename(&owl, Encoding::Utf8, on(">1<"), RdfXml::Edit).unwrap(),
            None
        );
        assert_eq!(renamed(">1<", "x").unwrap_err(), "nothing to rename here");
    }

    /// Definition, references, highlights, the type hierarchy and the
    /// reference lenses work in an RDF/XML document, and the prefix of a
    /// QName there is part of its IRI: no Turtle prefix to go to.
    /// An end tag's name is a use like its start tag's: a rename starts
    /// there and edits both, and references, highlights, definition and
    /// hover find it.
    #[test]
    fn an_end_tag_is_a_use_of_its_element() {
        let enc = Encoding::Utf8;
        let (_, owl_uri) = in_w("end.owl");
        let tx = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n\
            <ex:C rdf:about=\"http://example.org/s\">\n<ex:p>1</ex:p>\n</ex:C>\n\
            </rdf:RDF>\n";
        let owl = Arc::new(Analysis::with_syntax(
            owl_uri.clone(),
            tx,
            Arc::default(),
            true,
            Syntax::RdfXml,
        ));
        let mut k = Knowledge::default();
        k.set(&owl_uri, Source::Open, owl.clone());
        let range_of = |needle: &str, plus: usize, len: usize| {
            let o = offset_of(tx, needle, plus);
            owl.range(enc, Span::new(o, o + len as u32))
        };
        for (local, start, end) in [("C", "<ex:C", "</ex:C>"), ("p", "<ex:p", "</ex:p>")] {
            let at = owl.position(enc, offset_of(tx, end, 4));
            let want = [range_of(start, 1, 4), range_of(end, 2, 4)];
            let mut refs: Vec<Range> = references(&owl, &k, enc, at, true)
                .into_iter()
                .map(|l| l.range)
                .collect();
            refs.sort_by_key(|r| (r.start.line, r.start.character));
            assert_eq!(refs, want, "{local}");
            let lit: Vec<Range> = highlights(&owl, enc, at)
                .into_iter()
                .map(|h| h.range)
                .collect();
            assert_eq!(lit, want, "{local}");
            assert!(
                crate::features::hover::hover(&owl, &k, enc, at).is_some(),
                "{local}"
            );
            assert_eq!(
                prepare_rename(&owl, enc, at, RdfXml::Edit).unwrap(),
                Some(PrepareRenameResponse::Range(want[1])),
                "{local}"
            );
            let edit = renamed_at(&owl, &k, at, &format!("{local}2")).unwrap();
            assert_eq!(
                edited(&owl, &edit),
                tx.replace(&format!("ex:{local}>"), &format!("ex:{local}2>"))
                    .replace(&format!("<ex:{local} "), &format!("<ex:{local}2 ")),
                "{local}"
            );
        }
    }

    #[test]
    fn navigation_works_in_rdfxml() {
        let enc = Encoding::Utf8;
        for owl in [
            rdfxml_fixture::read(OWL_URI),
            rdfxml_fixture::written(OWL_URI, rdfxml_fixture::TURTLE),
        ] {
            let owl = Arc::new(owl);
            let mut k = Knowledge::default();
            k.set(OWL_URI, Source::Open, owl.clone());
            let class = "http://example.org/A";
            // A place where the cursor is on the class (the reference
            // found there is the cursor's).
            let offset = owl
                .refs_of(class)
                .map(|r| r.span.start)
                .find(|&o| owl.ref_at(o).is_some_and(|r| r.iri == class))
                .unwrap();
            let at = owl.position(enc, offset);
            let found = definition(&owl, &k, enc, at, None);
            assert!(!found.is_empty());
            assert!(found.iter().all(|l| l.uri.as_str() == OWL_URI));
            let refs = references(&owl, &k, enc, at, true);
            let spans: FxHashSet<Span> = owl.refs_of(class).map(|r| r.span).collect();
            assert_eq!(refs.len(), spans.len());
            assert!(highlights(&owl, enc, at).len() >= refs.len());
            let items = crate::features::hierarchy::prepare(&owl, &k, enc, at).unwrap();
            assert_eq!(items[0].data.as_ref().unwrap()["iri"], class);
            let lenses = crate::features::lens::code_lenses(&owl, enc, true);
            assert!(
                lenses
                    .iter()
                    .any(|l| l.data.as_ref().unwrap()["iri"] == class)
            );
        }
        // On the prefix part of a QName.
        let owl = Arc::new(rdfxml_fixture::written(OWL_URI, rdfxml_fixture::TURTLE));
        let mut k = Knowledge::default();
        k.set(OWL_URI, Source::Open, owl.clone());
        let text = rdfxml_fixture::TURTLE;
        let on = |plus| {
            let at = owl.position(enc, offset_of(text, "ex:a a ex:A", plus));
            definition(&owl, &k, enc, at, None)
        };
        let (prefix, local) = (on(8), on(10));
        assert!(!local.is_empty());
        assert_eq!(prefix, local);
    }
}
