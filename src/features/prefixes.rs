//! The prefixes in scope at an offset, where each binding comes from, and
//! the edits that declare a prefix.

use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::jsonld::context::ActiveContext;
use crate::jsonld::source::{DefId, UseKind};
use crate::syntax::lexer::{Kind, Token};
use crate::syntax::names::{
    Shortener, header_end, insertion_point, newline, shorten, turtle_token_edits,
};
use crate::syntax::{PrefixDecl, PrefixMap, Recent, Severity, Span, Syntax};
use lsp_types::{Range, TextEdit};
use rustc_hash::FxHashSet;
use std::cell::{Cell, OnceCell};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// The prefixes in scope at a position of a document.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scope(
    PrefixMap,
    /// In JSON-LD, the active context there, whose terms hold names that
    /// are no prefixes too.
    Option<ActiveContext>,
    /// The prefixes by namespace, made at the second [`Scope::shorten`]
    /// (a scope asked once, as JSON-LD's per use, tries its prefixes) and
    /// dropped when a prefix changes, so that a pass with many uses after
    /// the declarations makes it once.
    OnceCell<Shortener<String>>,
    /// Whether [`Scope::shorten`] was asked.
    Cell<bool>,
);

impl Scope {
    /// The external prefixes (prefixes.ttl and settings) alone, before any
    /// declaration of the document.
    fn outside(a: &Analysis) -> Scope {
        Scope(
            (*a.external).clone(),
            None,
            OnceCell::new(),
            Cell::new(false),
        )
    }

    /// Prefixes in scope at `offset`: the external ones, then the
    /// document's own, which win: in JSON-LD the prefix terms of the
    /// active context there, elsewhere the declarations that end before it.
    pub(crate) fn at(a: &Analysis, offset: u32) -> Scope {
        let mut scope = Scope::outside(a);
        match a.parsed.syntax {
            Syntax::JsonLd => {
                if let Some(ctx) = a.source_index.context_at(offset) {
                    for (term, iri) in ctx.prefix_terms() {
                        scope.0.insert(term.to_string(), iri.to_string());
                    }
                    scope.1 = Some(ctx.clone());
                }
            }
            // RDF/XML records no declarations: its XML namespaces are not
            // prefixes.
            Syntax::Turtle
            | Syntax::TriG
            | Syntax::NTriples
            | Syntax::NQuads
            | Syntax::RdfXml
            | Syntax::OwlFunctional
            | Syntax::OwlXml => {
                for p in a
                    .parsed
                    .prefixes
                    .iter()
                    .take_while(|p| p.span.end <= offset)
                {
                    scope.0.insert(p.name.clone(), p.iri.to_string());
                }
            }
        }
        scope
    }

    /// Prefixes in scope at `offset` of a query: the external ones, then
    /// the `PREFIX` lines that end before it.
    pub(crate) fn in_query(q: &SparqlAnalysis, offset: u32) -> Scope {
        let mut scope = Scope(
            (*q.external).clone(),
            None,
            OnceCell::new(),
            Cell::new(false),
        );
        for p in q
            .doc
            .structure()
            .prefixes
            .iter()
            .take_while(|p| p.span.end <= offset)
        {
            let iri = p.resolved.clone().unwrap_or_else(|| p.iri.clone());
            scope.0.insert(p.name.clone(), iri);
        }
        scope
    }

    /// Every prefix of the document: the scope at its end.
    pub(crate) fn whole(a: &Analysis) -> Scope {
        Scope::at(a, u32::MAX)
    }

    /// Whether a prefix declared as `name` here would take a name in use:
    /// a prefix's, or in JSON-LD any term's of the active context (a
    /// second definition of it would be a duplicate key).
    pub(crate) fn taken(&self, name: &str) -> bool {
        self.0.contains_key(name) || self.1.as_ref().is_some_and(|c| c.term(name).is_some())
    }

    /// `iri` as a prefixed name of this scope ([`shorten`]'s choice), if
    /// one writes it.
    pub(crate) fn shorten(&self, iri: &str) -> Option<String> {
        if self.2.get().is_none() && !self.3.replace(true) {
            return shorten(iri, &self.0);
        }
        let names = self.2.get_or_init(|| {
            Shortener::from_pairs(self.0.iter().map(|(p, ns)| (p.clone(), ns.clone())))
        });
        let (name, local) = names.split(iri)?;
        Some(format!("{name}:{local}"))
    }

    /// `iri` as a prefixed name of this scope, else `<iri>`. Does not escape:
    /// callers hold valid IRIs.
    pub(crate) fn write(&self, iri: &str) -> String {
        self.shorten(iri).unwrap_or_else(|| format!("<{iri}>"))
    }
}

/// [`Scope::at`] for a pass over a document in text order, or
/// [`Scope::in_query`] for one over a query: the scope at each offset
/// asked, for offsets that never decrease, kept up to date rather than
/// built anew.
pub(crate) struct Sweep<'a> {
    of: Swept<'a>,
    scope: Scope,
    /// The declarations applied so far.
    applied: usize,
}

/// What a [`Sweep`] goes over.
enum Swept<'a> {
    Document(&'a Analysis),
    Query(&'a SparqlAnalysis),
}

impl<'a> Sweep<'a> {
    pub(crate) fn new(a: &'a Analysis) -> Sweep<'a> {
        Sweep {
            of: Swept::Document(a),
            scope: Scope::outside(a),
            applied: 0,
        }
    }

    /// The sweep of a query: its `PREFIX` lines applied as the offsets
    /// pass them.
    pub(crate) fn query(q: &'a SparqlAnalysis) -> Sweep<'a> {
        Sweep {
            of: Swept::Query(q),
            scope: Scope(
                (*q.external).clone(),
                None,
                OnceCell::new(),
                Cell::new(false),
            ),
            applied: 0,
        }
    }

    /// The scope at `offset`, no less than the offset asked before.
    pub(crate) fn at(&mut self, offset: u32) -> &Scope {
        let a = match self.of {
            Swept::Query(q) => {
                let decls = &q.doc.structure().prefixes;
                while let Some(p) = decls.get(self.applied).filter(|p| p.span.end <= offset) {
                    let iri = p.resolved.clone().unwrap_or_else(|| p.iri.clone());
                    self.scope.insert(p.name.clone(), iri);
                    self.applied += 1;
                }
                return &self.scope;
            }
            Swept::Document(a) => a,
        };
        match a.parsed.syntax {
            Syntax::JsonLd => self.scope = Scope::at(a, offset),
            Syntax::Turtle
            | Syntax::TriG
            | Syntax::NTriples
            | Syntax::NQuads
            | Syntax::RdfXml
            | Syntax::OwlFunctional
            | Syntax::OwlXml => {
                let decls = &a.parsed.prefixes;
                while let Some(p) = decls.get(self.applied).filter(|p| p.span.end <= offset) {
                    self.scope.insert(p.name.clone(), p.iri.to_string());
                    self.applied += 1;
                }
            }
        }
        &self.scope
    }
}

/// Where the binding of a prefix name at an offset of a document comes
/// from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Binding<'a> {
    /// A declaration of the document.
    Declared(&'a PrefixDecl),
    /// A prefix term of a JSON-LD context, by its definition in the
    /// document's source index.
    Context(DefId),
    /// The prefixes.ttl the document takes its prefixes from: the
    /// declaration of it that holds ([`effective`]).
    PrefixFile(&'a PrefixDecl),
    /// The `prefixes` setting.
    Setting,
}

/// The binding of prefix `name` at `offset` of `a`: the last declaration of
/// it that ends before `offset`; else, for a prefix from outside the
/// document, the declaration in `pf`, the prefixes.ttl `a` takes its
/// prefixes from, which overrides the setting (without `pf`, every outside
/// prefix is the setting's). In JSON-LD, the prefix term the compact IRI
/// at `offset` is written with. `None` for a prefix not bound there.
pub(crate) fn binding<'a>(
    a: &'a Analysis,
    name: &str,
    offset: u32,
    pf: Option<&'a Analysis>,
) -> Option<Binding<'a>> {
    match a.parsed.syntax {
        Syntax::JsonLd => match a.source_index.use_at(offset)?.kind {
            UseKind::Compact { prefix, .. } if *a.source_index.definition(prefix).term == *name => {
                Some(Binding::Context(prefix))
            }
            _ => None,
        },
        Syntax::Turtle
        | Syntax::TriG
        | Syntax::NTriples
        | Syntax::NQuads
        | Syntax::RdfXml
        | Syntax::OwlFunctional
        | Syntax::OwlXml => {
            let own = a
                .parsed
                .prefixes
                .iter()
                .rev()
                .find(|p| p.name == name && p.span.end <= offset);
            if let Some(p) = own {
                return Some(Binding::Declared(p));
            }
            if !a.external.contains_key(name) {
                return None;
            }
            Some(match pf.and_then(|pf| effective(pf, name)) {
                Some(p) => Binding::PrefixFile(p),
                None => Binding::Setting,
            })
        }
    }
}

/// The declaration of `name` in `pf`, a prefixes.ttl, that holds for the
/// documents taking their prefixes from it: the last one, as the workspace
/// reads the file.
pub(crate) fn effective<'a>(pf: &'a Analysis, name: &str) -> Option<&'a PrefixDecl> {
    pf.parsed.prefixes.iter().rfind(|p| p.name == name)
}

/// The names of `a`'s declared prefixes that a prefixed name uses (a
/// declaration's own name is no use). A statement skipped by error
/// recovery records no uses, but its prefixed names still keep their
/// prefixes ([`recovered_names`]).
pub(crate) fn used_names(a: &Analysis) -> FxHashSet<&str> {
    let declared: FxHashSet<&str> = a.parsed.prefixes.iter().map(|p| p.name.as_str()).collect();
    let mut used: FxHashSet<&str> = FxHashSet::default();
    if declared.is_empty() {
        return used;
    }
    // Most documents use every prefix they declare, and early: stop at
    // the use that leaves none unused. A use of a name read already adds
    // nothing.
    let mut recent = Recent::default();
    for u in &a.parsed.prefix_uses {
        if recent.fresh(u.name)
            && declared.contains(u.name.as_str())
            && used.insert(u.name.as_str())
            && used.len() == declared.len()
        {
            return used;
        }
    }
    recovered_names(a, |_, n| {
        if let Some(n) = n.filter(|n| declared.contains(n)) {
            used.insert(n);
        }
    });
    used
}

/// The spans of `a`'s prefixed names written with prefix `name`, in text
/// order: its recorded uses, and those of the statements error recovery
/// skipped ([`recovered_names`]).
pub(crate) fn uses_of(a: &Analysis, name: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = a
        .parsed
        .prefix_uses
        .iter()
        .filter(|u| *u.name == *name)
        .map(|u| u.span)
        .collect();
    let recovered = recovered_names(a, |span, n| {
        if n == Some(name) {
            spans.push(span);
        }
    });
    if recovered {
        spans.sort_by_key(|s| s.start);
        spans.dedup();
    }
    spans
}

/// After a syntax error, calls `f` with each prefixed-name and IRI token
/// of `a` from the end of the last statement before the first error (the
/// statements before it are read in full), but those of a declaration (a
/// prefix's name and IRI, a base IRI), with its prefix for a prefixed name:
/// a statement skipped by error recovery records no uses or references,
/// but its names are among these. Without a syntax error nothing is
/// skipped, the recorded uses are all of them, and `f` is never called:
/// false.
pub(crate) fn recovered_names<'a>(
    a: &'a Analysis,
    mut f: impl FnMut(Span, Option<&'a str>),
) -> bool {
    let errors = a
        .parsed
        .errors
        .iter()
        .filter(|e| e.severity == Severity::Error);
    let Some(first) = errors.map(|e| e.span.start).min() else {
        return false;
    };
    let statements = &a.parsed.statements;
    let read = statements.partition_point(|s| s.span.end <= first);
    let from = read.checked_sub(1).map_or(0, |i| statements[i].span.end);
    let tokens = a.tokens_or_lexed();
    // The two tokens before, comments left out.
    let mut before = [Kind::Comment; 2];
    for t in &tokens[tokens.partition_point(|t| t.start < from)..] {
        let declared = match before {
            [_, Kind::PrefixDirective | Kind::SparqlPrefix] => t.kind == Kind::PName,
            [Kind::PrefixDirective | Kind::SparqlPrefix, Kind::PName]
            | [_, Kind::BaseDirective | Kind::SparqlBase] => t.kind == Kind::Iri,
            _ => false,
        };
        let span = Span::new(t.start, t.end);
        match t.kind {
            _ if declared => {}
            Kind::PName => {
                let text = &a.text[t.start as usize..t.end as usize];
                f(span, Some(text.split(':').next().unwrap_or(text)));
            }
            Kind::Iri => f(span, None),
            _ => {}
        }
        if t.kind != Kind::Comment {
            before = [before[1], t.kind];
        }
    }
    true
}

/// How reasoning names an IRI in a document, in hover and in diagnostics
/// alike, in every RDF syntax: with the document's own prefixes (its
/// declarations, or the prefix terms of a JSON-LD `@context`), then with
/// the project's (`prefixes.ttl` and the `prefixes` setting, which N-Triples
/// and N-Quads documents only name with), then with a well-known
/// vocabulary's, else as `<iri>`. A prefix name means one namespace: a
/// project prefix the document declares, or a well-known one either
/// declares, is not used for its own namespace.
pub(crate) struct Naming {
    own: PrefixMap,
    /// The project's prefixes whose names the document does not declare.
    project: Arc<PrefixMap>,
}

impl Naming {
    /// Naming at `offset` of `a` (`u32::MAX`: the whole document), with the
    /// project's prefixes for it, `project`.
    pub(crate) fn at(a: &Analysis, offset: u32, project: Arc<PrefixMap>) -> Naming {
        let own = match a.parsed.syntax {
            Syntax::JsonLd => context_prefixes(&a.source_index, offset),
            // RDF/XML declares none: its XML namespaces are not prefixes. An
            // OWL Functional document's `Prefix( … )` declarations, and an
            // OWL/XML document's `Prefix` elements, hold for the whole
            // document.
            Syntax::Turtle
            | Syntax::TriG
            | Syntax::NTriples
            | Syntax::NQuads
            | Syntax::RdfXml
            | Syntax::OwlFunctional
            | Syntax::OwlXml => a
                .parsed
                .prefixes
                .iter()
                .take_while(|p| p.span.end <= offset)
                .map(|p| (p.name.clone(), p.iri.to_string()))
                .collect(),
        };
        let project = if project.keys().any(|p| own.contains_key(p)) {
            let rest = project.iter().filter(|(p, _)| !own.contains_key(*p));
            Arc::new(rest.map(|(p, ns)| (p.clone(), ns.clone())).collect())
        } else {
            project
        };
        Naming { own, project }
    }

    /// `iri` as `prefix:local`, else `<iri>`.
    pub(crate) fn name(&self, iri: &str) -> String {
        shorten(iri, &self.own)
            .or_else(|| shorten(iri, &self.project))
            .or_else(|| {
                vocabulary_name(iri, |name| {
                    self.own.contains_key(name) || self.project.contains_key(name)
                })
            })
            .unwrap_or_else(|| format!("<{iri}>"))
    }
}

/// `iri` as `prefix:local` with the prefix of its well-known vocabulary,
/// unless `taken` says that name is bound here: then it means another
/// namespace (or would have written `iri` already), and two IRIs would
/// show as one name.
pub(crate) fn vocabulary_name(iri: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    let (v, local) = crate::vocab::VOCABS.lookup(iri)?;
    if local.is_empty() || taken(v.prefix) {
        return None;
    }
    shorten(
        iri,
        &PrefixMap::from_iter([(v.prefix.into(), v.namespace.into())]),
    )
}

/// The prefix terms of a JSON-LD document's contexts: the context at
/// `offset` first, then the others in text order; a term's first definition
/// wins.
fn context_prefixes(index: &crate::jsonld::SourceIndex, offset: u32) -> PrefixMap {
    let mut out = PrefixMap::default();
    for ctx in index.context_at(offset).into_iter().chain(index.contexts()) {
        for (term, iri) in ctx.prefix_terms() {
            if !out.contains_key(term) {
                out.insert(term.to_string(), iri.to_string());
            }
        }
    }
    out
}

impl Deref for Scope {
    type Target = PrefixMap;
    fn deref(&self) -> &PrefixMap {
        &self.0
    }
}

impl DerefMut for Scope {
    /// The prefixes, to change: the names by namespace go, and the next
    /// [`Scope::shorten`] is the first again.
    fn deref_mut(&mut self) -> &mut PrefixMap {
        self.2.take();
        self.3.set(false);
        &mut self.0
    }
}

/// The keyword a declaration added to `a` starts with, in the style the
/// document already uses: `PREFIX` when its last declaration is SPARQL-style,
/// else `@prefix`. A Turtle or TriG declaration starts with its keyword,
/// and only `@prefix` with `@`: no token is read.
pub(crate) fn declaration_keyword(a: &Analysis) -> &'static str {
    let sparql = a.parsed.syntax.has_prefixes()
        && a.parsed.prefixes.last().is_some_and(|p: &PrefixDecl| {
            a.text.as_bytes().get(p.span.start as usize) != Some(&b'@')
        });
    if sparql { "PREFIX" } else { "@prefix" }
}

/// One declaration line in the style the document already uses (see
/// [`declaration_keyword`]), ended by the document's line ending.
pub(crate) fn declaration_line(a: &Analysis, prefix: &str, ns: &str) -> String {
    let nl = newline(&a.text);
    if declaration_keyword(a) == "PREFIX" {
        format!("PREFIX {prefix}: <{ns}>{nl}")
    } else {
        format!("@prefix {prefix}: <{ns}> .{nl}")
    }
}

/// Where a declaration line goes for text from `before` on, by
/// [`insertion_point`]: after the last declaration that ends before `before`
/// outside a TriG graph block, else after the file's header comment. The
/// flag says the line must start with a line break.
pub(crate) fn declaration_point(a: &Analysis, before: u32) -> (usize, bool) {
    let (text, tokens, graphs) = (&a.text, a.tokens(), &a.parsed.graphs);
    let in_graph = |s: Span| {
        graphs[..graphs.partition_point(|g| g.span.start <= s.start)]
            .last()
            .is_some_and(|g| s.end <= g.span.end)
    };
    let anchor = a
        .parsed
        .prefixes
        .iter()
        .rev()
        .find(|p| p.span.end <= before && !in_graph(p.span))
        .map(|p| p.span.end as usize);
    let anchor = anchor.unwrap_or_else(|| {
        let comments = tokens.iter().take_while(|t| t.kind == Kind::Comment);
        header_end(text, comments.map(|t| Span::new(t.start, t.end)))
    });
    let next = tokens[tokens.partition_point(|t| (t.start as usize) < anchor)..]
        .iter()
        .find(|t| t.kind != Kind::Comment)
        .map_or(text.len(), |t| t.start as usize);
    insertion_point(text, anchor, next, before as usize)
}

/// The edit that declares `prefix` as `ns`: see [`declarations_edit`].
pub(crate) fn declaration_edit(
    a: &Analysis,
    enc: Encoding,
    prefix: &str,
    ns: &str,
    before: u32,
) -> TextEdit {
    declarations_edit(a, enc, &[(prefix, ns)], before)
}

/// The edit that declares each of `decls` (prefix, namespace), one line
/// each, for text from `before` on, at [`declaration_point`]. A prefix that
/// is used before `before` without a declaration there moves the point back
/// to that first use, so the declaration precedes every use it serves. The
/// text is an insertion through [`turtle_token_edits`], so it fuses with no
/// neighbour (`.` then `1` is the decimal `.1`).
pub(crate) fn declarations_edit(
    a: &Analysis,
    enc: Encoding,
    decls: &[(&str, &str)],
    before: u32,
) -> TextEdit {
    let first_use = a
        .parsed
        .prefix_uses
        .iter()
        .filter(|u| !u.resolved && decls.iter().any(|(p, _)| *p == &*u.name))
        .map(|u| u.span.start)
        .min();
    let before = first_use.map_or(before, |u| u.min(before));
    let (at, break_first) = declaration_point(a, before);
    let lines: String = decls
        .iter()
        .map(|(p, ns)| declaration_line(a, p, ns))
        .collect();
    let nl = newline(&a.text);
    let text = if break_first {
        format!("{nl}{}", lines.trim_end_matches(nl))
    } else {
        lines
    };
    let at = Span::new(at as u32, at as u32);
    // Never `None`: a space keeps any two Turtle tokens apart.
    let edits = turtle_token_edits(&a.text, a.tokens(), vec![(at, text.clone())]);
    let mut new_text = edits.and_then(|mut e| e.pop()).map_or(text, |e| e.1);
    // A space would leave data on the declaration's line: end it with a line break.
    if let Some(t) = new_text.strip_suffix(' ') {
        new_text = format!("{t}{nl}");
    }
    let pos = a.position(enc, at.start);
    TextEdit {
        range: Range::new(pos, pos),
        new_text,
    }
}

/// A run of prefix declarations: those with only comments and `@base` or
/// `VERSION` directives between them (a comment between such a directive
/// and its value too). A statement, or anything else, ends a run.
pub(crate) struct DirectiveRun<'a> {
    pub(crate) decls: &'a [PrefixDecl],
    /// Whether only comments and directives come before it: the run that
    /// leads the document.
    pub(crate) leading: bool,
    /// Whether a `@base` or `VERSION` directive sits between two of its
    /// declarations.
    pub(crate) mixed: bool,
}

/// The runs of prefix declarations of `a`, in text order, found in one
/// pass over the declarations and the tokens between them. A document
/// without tokens (OWL Functional, OWL/XML) declares its prefixes before
/// its axioms: one run.
pub(crate) fn directive_runs(a: &Analysis) -> impl Iterator<Item = DirectiveRun<'_>> {
    let decls = &a.parsed.prefixes;
    let tokens = a.tokens();
    let between = move |from: u32, to: u32| {
        let lo = tokens.partition_point(|t| t.start < from);
        directives_only(tokens[lo..].iter().take_while(move |t| t.start < to))
    };
    let mut i = 0;
    std::iter::from_fn(move || {
        let start = i;
        let first = decls.get(start)?;
        let leading = start == 0 && between(0, first.span.start).is_some();
        let mut mixed = false;
        i += 1;
        while let Some(next) = decls.get(i) {
            match between(decls[i - 1].span.end, next.span.start) {
                Some(directive) => mixed |= directive,
                None => break,
            }
            i += 1;
        }
        Some(DirectiveRun {
            decls: &decls[start..i],
            leading,
            mixed,
        })
    })
}

/// Whether `tokens` hold only comments and `@base` or `VERSION` directives:
/// `None` if anything else, else whether a directive is among them.
fn directives_only<'t>(tokens: impl Iterator<Item = &'t Token>) -> Option<bool> {
    let mut tokens = tokens.filter(|t| t.kind != Kind::Comment).peekable();
    let mut any = false;
    while let Some(t) = tokens.next() {
        if !matches!(
            t.kind,
            Kind::BaseDirective | Kind::SparqlBase | Kind::VersionDirective | Kind::SparqlVersion
        ) {
            return None;
        }
        any = true;
        tokens.next_if(|t| matches!(t.kind, Kind::Iri | Kind::String));
        tokens.next_if(|t| t.kind == Kind::Dot);
    }
    Some(any)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn analysis(text: &str) -> Analysis {
        Analysis::new(
            "file:///t/doc.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        )
    }

    #[test]
    fn naming_never_writes_a_prefix_the_document_or_project_uses_for_another_namespace() {
        let a = analysis(
            "@prefix ex: <http://example.org/new/> .\n\
             @prefix owl: <http://example.org/mine/> .\n",
        );
        let project = PrefixMap::from_iter([
            ("ex".to_string(), "http://example.org/old/".to_string()),
            ("rdfs".to_string(), "http://example.org/vocab/".to_string()),
        ]);
        let naming = Naming::at(&a, u32::MAX, Arc::new(project));
        assert_eq!(naming.name("http://example.org/new/a"), "ex:a");
        // The document's `ex:` is another namespace: no `ex:` for this one.
        assert_eq!(
            naming.name("http://example.org/old/b"),
            "<http://example.org/old/b>"
        );
        // A built-in name the document or the project uses otherwise.
        let owl = "http://www.w3.org/2002/07/owl#Thing";
        assert_eq!(naming.name(owl), format!("<{owl}>"));
        let rdfs = "http://www.w3.org/2000/01/rdf-schema#Class";
        assert_eq!(naming.name(rdfs), format!("<{rdfs}>"));
        assert_eq!(naming.name("http://example.org/vocab/c"), "rdfs:c");
        // One nobody uses stays.
        assert_eq!(
            naming.name("http://www.w3.org/2004/02/skos/core#Concept"),
            "skos:Concept"
        );
    }

    /// A scope whose prefixes change is asked once again before it makes
    /// its index: a single `shorten` after each declaration tries the
    /// prefixes, and the second makes the index.
    #[test]
    fn a_changed_scope_asked_once_makes_no_index() {
        let mut scope = Scope::default();
        scope.insert("a".into(), "http://e.org/a/".into());
        assert_eq!(scope.shorten("http://e.org/a/x").as_deref(), Some("a:x"));
        scope.insert("b".into(), "http://e.org/b/".into());
        assert_eq!(scope.shorten("http://e.org/b/x").as_deref(), Some("b:x"));
        assert!(scope.2.get().is_none());
        assert_eq!(scope.shorten("http://e.org/a/y").as_deref(), Some("a:y"));
        assert!(scope.2.get().is_some());
    }

    #[test]
    fn scope_holds_the_declarations_above_the_offset() {
        let text = "@prefix a: <http://a/> .\na:x a:p a:o .\n@prefix a: <http://a2/> .\n@prefix b: <http://b/> .\na:y a:p a:o .\n";
        let a = analysis(text);
        let at = |needle: &str| text.find(needle).unwrap() as u32;
        assert!(Scope::at(&a, 0).is_empty());
        let first = Scope::at(&a, at("a:x"));
        assert_eq!(first.get("a").map(String::as_str), Some("http://a/"));
        assert!(!first.contains_key("b"));
        let last = Scope::at(&a, at("a:y"));
        assert_eq!(last.get("a").map(String::as_str), Some("http://a2/"));
        assert!(last.contains_key("b"));
        assert_eq!(Scope::whole(&a).len(), 2);
        // The sweep gives the same scopes, in one pass.
        let mut sweep = Sweep::new(&a);
        for o in [0, at("a:x"), at("a:y"), u32::MAX] {
            assert_eq!(**sweep.at(o), *Scope::at(&a, o), "{o}");
        }
        // And in a query: a use between two `PREFIX ex:` lines is written
        // with the first.
        let text = "PREFIX ex: <http://one/>\nINSERT DATA { ex:a ex:b 0 } ;\nPREFIX ex: <http://two/>\nPREFIX b: <http://b/>\nINSERT DATA { ex:a ex:b 1 }\n";
        let q = SparqlAnalysis::new("file:///t/u.ru".into(), text, Arc::default());
        let at = |needle: &str| text.find(needle).unwrap() as u32;
        let mut sweep = Sweep::query(&q);
        for o in [0, at("ex:a ex:b 0"), at("ex:a ex:b 1"), u32::MAX] {
            assert_eq!(**sweep.at(o), *Scope::in_query(&q, o), "{o}");
        }
        let mut sweep = Sweep::query(&q);
        assert_eq!(sweep.at(at("ex:a ex:b 0")).write("http://one/x"), "ex:x");
        assert_eq!(
            sweep.at(at("ex:a ex:b 0")).write("http://two/x"),
            "<http://two/x>"
        );
        assert_eq!(
            sweep.at(at("ex:a ex:b 1")).write("http://one/x"),
            "<http://one/x>"
        );
        assert_eq!(sweep.at(at("ex:a ex:b 1")).write("http://two/x"), "ex:x");
    }

    /// B2/T1/b2-T1-7, Turtle half: N declarations, then N uses written
    /// through one sweep (as a term rename writes them) take time in
    /// proportion to N: the scope's names are looked up, not scanned per
    /// use. N = 2,000 and 4,000; short runs, the best of seven each; at
    /// most 2.2 times plus 5 ms, as the other scaling tests.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_writing_many_uses_through_a_sweep_is_linear() {
        let time = |n: usize| {
            let mut text: String = (0..n)
                .map(|i| format!("@prefix p{i}: <http://example.org/p{i}/> .\n"))
                .collect();
            let start = text.len();
            text.push_str(&"p0:s p0:p p0:o .\n".repeat(n));
            let a = analysis(&text);
            let uses: Vec<u32> = (0..n).map(|i| (start + i * 17) as u32).collect();
            let run = || {
                let t = std::time::Instant::now();
                let mut sweep = Sweep::new(&a);
                let written: usize = uses
                    .iter()
                    .map(|&o| sweep.at(o).write("http://example.org/p0/q").len())
                    .sum();
                (t.elapsed(), written)
            };
            let (took, written) = (0..7).map(|_| run()).min().unwrap();
            assert_eq!(written, n * "p0:q".len());
            took.as_secs_f64() * 1e3
        };
        let (small, large) = (time(2_000), time(4_000));
        assert!(
            large <= 2.2 * small + 5.0,
            "2,000 uses {small:.2} ms, 4,000 {large:.2} ms"
        );
    }

    #[test]
    fn a_binding_names_where_the_prefix_comes_from() {
        let text = "ex:a ex:p ex:o .\n@prefix ex: <http://one/> .\nex:b ex:p ex:o .\n@prefix ex: <http://two/> .\n";
        let external = PrefixMap::from_iter([
            ("ex".to_string(), "urn:shared:".to_string()),
            ("set".to_string(), "urn:set:".to_string()),
        ]);
        let a = Analysis::new("file:///t/doc.ttl".into(), text, Arc::new(external), true);
        let pf = analysis("@prefix ex: <urn:old:> .\n@prefix ex: <urn:shared:> .\n");
        let at = |needle: &str| text.find(needle).unwrap() as u32;
        let declared = |b: Option<Binding>| match b {
            Some(Binding::Declared(p)) => p.iri.to_string(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            declared(binding(&a, "ex", at("ex:b"), Some(&pf))),
            "http://one/"
        );
        assert_eq!(declared(binding(&a, "ex", u32::MAX, None)), "http://two/");
        // Before the first declaration: the prefixes.ttl's last one.
        match binding(&a, "ex", at("ex:a"), Some(&pf)) {
            Some(Binding::PrefixFile(p)) => assert_eq!(&*p.iri, "urn:shared:"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(binding(&a, "ex", 0, None), Some(Binding::Setting)));
        assert!(matches!(
            binding(&a, "set", 0, Some(&pf)),
            Some(Binding::Setting)
        ));
        assert!(binding(&a, "nope", u32::MAX, Some(&pf)).is_none());
        assert_eq!(effective(&pf, "ex").map(|p| p.span.start), Some(25));
    }

    #[test]
    fn a_jsonld_scope_holds_the_prefix_terms_of_the_context_there() {
        let text = r#"{"@context":{"ex":"http://example.org/","b":"_:b","name":"http://example.org/name","no":{"@id":"http://no/","@prefix":false}},"ex:label":{"@context":{"ex":"http://inner/"},"ex:x":"y"}}"#;
        let a = Analysis::new("file:///t/doc.jsonld".into(), text, Arc::default(), true);
        let at = |needle: &str| text.find(needle).unwrap() as u32 + 1;
        let outer = Scope::at(&a, at("ex:label"));
        assert_eq!(
            outer.iter().collect::<Vec<_>>(),
            [(&"ex".to_string(), &"http://example.org/".to_string())]
        );
        let inner = Scope::at(&a, at("ex:x"));
        assert_eq!(inner.get("ex").map(String::as_str), Some("http://inner/"));
        let mut sweep = Sweep::new(&a);
        assert_eq!(**sweep.at(at("ex:label")), *outer);
        assert_eq!(**sweep.at(at("ex:x")), *inner);
        match binding(&a, "ex", at("ex:x"), None) {
            Some(Binding::Context(id)) => {
                assert_eq!(
                    a.source_index.definition(id).iri.as_deref(),
                    Some("http://inner/")
                )
            }
            other => panic!("{other:?}"),
        }
        assert!(binding(&a, "no", at("ex:x"), None).is_none());
    }

    #[test]
    fn used_names_count_the_prefixed_names_of_a_skipped_statement() {
        let used = |text: &str| {
            let a = analysis(text);
            let mut names: Vec<String> = used_names(&a).into_iter().map(String::from).collect();
            names.sort();
            names
        };
        let decls =
            "@prefix a: <http://a/> .\n@prefix b: <http://b/> .\n@prefix c: <http://c/> .\n";
        assert_eq!(used(&format!("{decls}a:x a:p b:o .\n")), ["a", "b"]);
        assert_eq!(
            used(&format!("{decls}a:x a:p b:o .\n.c:s) d:p a:o .\n")),
            ["a", "b", "c"]
        );
        assert!(used("a:x a:p a:o .\n").is_empty());
    }

    /// The text after inserting the declaration of `ex:` for the first use.
    fn declared(text: &str) -> String {
        let a = analysis(text);
        let e = declaration_edit(&a, Encoding::Utf8, "ex", "http://ex/", u32::MAX);
        let at = a.offset(Encoding::Utf8, e.range.start).unwrap() as usize;
        format!("{}{}{}", &text[..at], e.new_text, &text[at..])
    }

    #[test]
    fn a_declaration_goes_before_the_first_use_it_serves() {
        // After the last declaration above the use, not after the last one.
        assert_eq!(
            declared("@prefix a: <http://a/> .\nex:s a:p a:o .\n@prefix b: <http://b/> .\n"),
            "@prefix a: <http://a/> .\n@prefix ex: <http://ex/> .\nex:s a:p a:o .\n@prefix b: <http://b/> .\n"
        );
        // No declaration above it: the top, below the header comment.
        assert_eq!(
            declared("# header\nex:s ex:p ex:o .\n@prefix b: <http://b/> .\n"),
            "# header\n@prefix ex: <http://ex/> .\nex:s ex:p ex:o .\n@prefix b: <http://b/> .\n"
        );
        // The use shares the declaration's line.
        assert_eq!(
            declared("@prefix a: <http://a/> . ex:s a:p a:o .\n"),
            "@prefix a: <http://a/> .\n@prefix ex: <http://ex/> . ex:s a:p a:o .\n"
        );
        // A last line without a break.
        assert_eq!(
            declared("@prefix a: <http://a/> .\nex:s a:p a:o ."),
            "@prefix a: <http://a/> .\n@prefix ex: <http://ex/> .\nex:s a:p a:o ."
        );
    }

    #[test]
    fn a_declaration_never_splits_a_token_or_statement() {
        let cases = [
            // Data, then a line break inside the statement.
            (
                "@prefix a: <http://a/> . a:s\n  ex:p a:o .\n",
                "@prefix a: <http://a/> .\n@prefix ex: <http://ex/> . a:s\n  ex:p a:o .\n",
            ),
            // A line break inside a string on the declaration's line.
            (
                "@prefix a: <http://a/> . a:s a:p \"\"\"x\ny\"\"\" .\nex:s a:p a:o .\n",
                "@prefix a: <http://a/> .\n@prefix ex: <http://ex/> . a:s a:p \"\"\"x\ny\"\"\" .\nex:s a:p a:o .\n",
            ),
            // `\r` line breaks.
            (
                "@prefix a: <http://a/> .\ra:s a:p \"\"\"x\ny\"\"\" .\rex:s a:p a:o .\r",
                "@prefix a: <http://a/> .\r@prefix ex: <http://ex/> .\ra:s a:p \"\"\"x\ny\"\"\" .\rex:s a:p a:o .\r",
            ),
            (
                "@prefix a: <http://a/> .\r# note\rex:s a:p a:o .\r",
                "@prefix a: <http://a/> .\r@prefix ex: <http://ex/> .\r# note\rex:s a:p a:o .\r",
            ),
            (
                "# c\rex:s a:p a:o .",
                "# c\r@prefix ex: <http://ex/> .\rex:s a:p a:o .",
            ),
            // The header ends at a blank line: a doc comment stays on its statement.
            (
                "# licence\n\n# doc\nex:s a:p a:o .\n",
                "# licence\n@prefix ex: <http://ex/> .\n\n# doc\nex:s a:p a:o .\n",
            ),
            // `.` then `1` would be the decimal `.1`.
            (
                "PREFIX a: <http://a/>1\nex:s a:p a:o .\n@prefix b: <http://b/> .\n",
                "PREFIX a: <http://a/>\n@prefix ex: <http://ex/> .\n1\nex:s a:p a:o .\n@prefix b: <http://b/> .\n",
            ),
        ];
        for (text, after) in cases {
            assert_eq!(declared(text), after, "{text:?}");
        }
        // A declaration inside a TriG graph block is no anchor.
        let text =
            "@prefix a: <http://a/> .\na:g {\n  @prefix b: <http://b/> .\n}\nex:s a:p a:o .\n";
        let a = Analysis::new(
            "file:///t/doc.trig".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        );
        assert_eq!(declaration_point(&a, u32::MAX), (25, false));
    }

    /// A1/S1/S1-5: the keyword of each fix's title is found from the last
    /// declaration alone, not by a scan of the tokens per fix: N and 2N
    /// undeclared uses (N = 1,500) after an `@prefix` declaration, checked
    /// with fixes, take about twice the time. Short runs, the best of 15
    /// each, so that one the loaded machine does not interrupt is among
    /// them; at most 2.2 times plus 5 ms, as the other scaling tests.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_fixes_for_many_undeclared_uses_after_an_at_prefix_are_linear() {
        use crate::batch::{BatchFile, Options, analyse};
        let time = |n: usize| {
            let mut text = String::from("@prefix ex: <http://example.org/> .\n");
            for i in 0..n {
                text.push_str(&format!("ex:s{i} foaf:name \"n{i}\" .\n"));
            }
            let files = [BatchFile::named("a.ttl", text, false)];
            let opts = Options {
                fixes: true,
                ..Options::default()
            };
            let run = || {
                let start = std::time::Instant::now();
                let r = analyse(&files, &Default::default(), &opts);
                assert_eq!(r.files[0].problems.len(), n);
                assert!(
                    r.files[0].problems[0].fixes[0]
                        .title
                        .starts_with("Add @prefix foaf:")
                );
                start.elapsed()
            };
            (0..15).map(|_| run()).min().unwrap().as_secs_f64() * 1e3
        };
        let (small, large) = (time(1_500), time(3_000));
        assert!(
            large <= 2.2 * small + 5.0,
            "1,500 uses {small:.2} ms, 3,000 {large:.2} ms"
        );
    }

    #[test]
    fn inserted_lines_end_like_the_file() {
        assert_eq!(
            declared("@prefix a: <http://a/> .\r\nex:s a:p a:o .\r\n"),
            "@prefix a: <http://a/> .\r\n@prefix ex: <http://ex/> .\r\nex:s a:p a:o .\r\n"
        );
        assert_eq!(
            declared("# c\r\nex:s ex:p ex:o ."),
            "# c\r\n@prefix ex: <http://ex/> .\r\nex:s ex:p ex:o ."
        );
        // A file with no line break yet uses `\n`.
        assert_eq!(
            declared("PREFIX a: <http://a/>"),
            "PREFIX a: <http://a/>\nPREFIX ex: <http://ex/>"
        );
    }
}
