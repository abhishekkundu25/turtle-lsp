//! Document symbols (outline), workspace symbols and folding ranges.

use super::prefixes::{Scope, directive_runs};
use crate::analysis::{Analysis, Encoding};
use crate::features::navigation::uri;
use crate::knowledge::{
    DocId, Knowledge, Source, TERM_CLASS, TERM_ONTOLOGY, TERM_PROPERTY, TERM_SHAPE, types_kind,
};
use crate::syntax::lexer::{Kind, tokenize};
use crate::syntax::names::shorten;
use crate::syntax::{GraphName, Iri, IriMap, Span, Statement, Syntax, lines};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;

/// The most types an outline detail names; it counts the others (decision
/// D7(d)).
const DETAIL_TYPES: usize = 3;

/// The kind `a` gives `iri`, typed `types` there: from its types, and from
/// its `rdfs:subClassOf` and `rdfs:subPropertyOf` statements.
fn kind_for(a: &Analysis, iri: &Iri, types: &[Iri]) -> SymbolKind {
    let len = |m: &IriMap<Vec<Iri>>| m.get(iri).map_or(0, Vec::len);
    let mut bits = types_kind(types);
    let properties = len(&a.super_properties);
    if properties > 0 {
        bits |= TERM_PROPERTY;
    }
    if len(&a.supers) > properties {
        bits |= TERM_CLASS;
    }
    kind_of(bits)
}

fn kind_of(bits: u8) -> SymbolKind {
    if bits & TERM_CLASS != 0 {
        SymbolKind::CLASS
    } else if bits & TERM_PROPERTY != 0 {
        SymbolKind::PROPERTY
    } else if bits & TERM_SHAPE != 0 {
        SymbolKind::INTERFACE
    } else if bits & TERM_ONTOLOGY != 0 {
        SymbolKind::PACKAGE
    } else {
        SymbolKind::OBJECT
    }
}

fn written(text: &str, span: Span) -> &str {
    text.get(span.start as usize..span.end as usize)
        .unwrap_or("")
}

#[allow(deprecated)]
pub fn document_symbols(a: &Analysis, enc: Encoding) -> Vec<DocumentSymbol> {
    let text: &str = &a.text;
    let mut out = Vec::new();
    // The symbol covers the first run of declarations and lists them all.
    if let Some(run) = directive_runs(a).next() {
        let first = run.decls[0].span;
        let last = run.decls[run.decls.len() - 1].span;
        out.push(DocumentSymbol {
            name: "prefixes".into(),
            detail: Some(format!("{}", a.parsed.prefixes.len())),
            kind: SymbolKind::NAMESPACE,
            tags: None,
            deprecated: None,
            range: a.range(enc, Span::new(first.start, last.end)),
            selection_range: a.range(enc, first),
            children: Some(
                a.parsed
                    .prefixes
                    .iter()
                    .map(|p| DocumentSymbol {
                        name: format!("{}:", p.name),
                        detail: Some(p.iri.to_string()),
                        kind: SymbolKind::NAMESPACE,
                        tags: None,
                        deprecated: None,
                        range: a.range(enc, p.span),
                        selection_range: a.range(enc, p.name_span),
                        children: None,
                    })
                    .collect(),
            ),
        });
    }
    let prefixes = a.prefix_map();
    // Only JSON-LD has statements that are graphs; looked up once, not per statement.
    let graph_spans: FxHashSet<Span> = match a.parsed.syntax {
        Syntax::JsonLd => a.parsed.graphs.iter().map(|g| g.span).collect(),
        Syntax::Turtle
        | Syntax::TriG
        | Syntax::NTriples
        | Syntax::NQuads
        | Syntax::RdfXml
        | Syntax::OwlFunctional
        | Syntax::OwlXml => FxHashSet::default(),
    };
    // A subject is named as written, except in RDF/XML, where its span is
    // an XML tag or attribute, and in OWL Functional syntax and OWL/XML,
    // whose axioms name a term many times: there its IRI names it,
    // shortened by the document's prefixes. Such a document's statement
    // has a subject where it defines its IRI (its declaration), so each
    // term is listed once.
    let name = |iri: &Iri, span: Span| match a.parsed.syntax {
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads | Syntax::JsonLd => {
            written(text, span).to_string()
        }
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => {
            shorten(iri, &prefixes).unwrap_or_else(|| iri.to_string())
        }
    };
    // A subject's kind and detail: its label, else its first types and the
    // number of the others. Kept for a subject with more types than that,
    // whose statements would each read them all.
    let many: RefCell<IriMap<(SymbolKind, Option<String>)>> = RefCell::default();
    let about = |iri: &Iri| {
        let types = a.types.get(iri).map_or(&[][..], Vec::as_slice);
        let shown = || {
            let detail = a.label(iri).map(str::to_string).or_else(|| {
                let short = |t: &Iri| shorten(t, &prefixes).unwrap_or_else(|| t.to_string());
                let first: Vec<String> = types.iter().take(DETAIL_TYPES).map(short).collect();
                let more = types.len().saturating_sub(DETAIL_TYPES);
                let count = if more > 0 {
                    format!(", … (+{more})")
                } else {
                    String::new()
                };
                (!types.is_empty()).then(|| first.join(", ") + &count)
            });
            (kind_for(a, iri, types), detail)
        };
        if types.len() <= DETAIL_TYPES {
            return shown();
        }
        many.borrow_mut().entry(*iri).or_insert_with(shown).clone()
    };
    let subject = |st: &Statement| {
        // A JSON-LD graph node is shown as its graph, not also as a subject.
        if graph_spans.contains(&st.span) {
            return None;
        }
        let (iri, span) = st.subject.as_ref()?;
        let (kind, detail) = about(iri);
        Some(DocumentSymbol {
            name: name(iri, *span),
            detail,
            kind,
            tags: None,
            deprecated: None,
            range: a.range(enc, Span::new(st.span.start, st.span.end.max(span.end))),
            selection_range: a.range(enc, *span),
            children: None,
        })
    };
    let statements = &a.parsed.statements;
    if statements.iter().any(|st| st.graph.is_some()) {
        out.extend(quad_symbols(a, text, enc, &subject, &about));
        return out;
    }
    // TriG graph blocks are containers for the subjects inside them.
    let (mut next, mut inside) = (0, 0);
    for g in &a.parsed.graphs {
        let (from, to) = (g.statements.start as usize, g.statements.end as usize);
        if from < next || g.span.start < inside {
            continue; // nested inside the previous graph
        }
        inside = g.span.end;
        out.extend(statements[next.min(from)..from].iter().filter_map(subject));
        let name_span = g
            .name_span
            .unwrap_or(Span::new(g.span.start, g.span.start + 1));
        out.push(DocumentSymbol {
            name: match g.name_span {
                Some(s) => written(text, s).to_string(),
                None => "{ } default graph".into(),
            },
            detail: Some("graph".into()),
            kind: SymbolKind::NAMESPACE,
            tags: None,
            deprecated: None,
            range: a.range(enc, g.span),
            selection_range: a.range(enc, name_span),
            children: Some(
                statements[from.min(to)..to.min(statements.len())]
                    .iter()
                    .filter_map(subject)
                    .collect(),
            ),
        });
        next = to;
    }
    out.extend(
        statements[next.min(statements.len())..]
            .iter()
            .filter_map(subject),
    );
    out
}

/// N-Quads: one container per graph, where the graph first appears, holding
/// one entry per distinct subject of its quads (wherever they are); the
/// default graph's statements stay at the top level.
#[allow(deprecated)]
fn quad_symbols(
    a: &Analysis,
    text: &str,
    enc: Encoding,
    subject: &dyn Fn(&Statement) -> Option<DocumentSymbol>,
    about: &dyn Fn(&Iri) -> (SymbolKind, Option<String>),
) -> Vec<DocumentSymbol> {
    struct Entry<'s> {
        st: &'s Statement,
        name: Span,
        range: Span,
    }
    /// A subject's identity: its IRI, or its blank node label.
    #[derive(PartialEq, Eq, Hash)]
    enum Subject<'s> {
        Iri(Iri),
        Blank(&'s str),
    }
    enum Top<'s> {
        Statement(&'s Statement),
        Graph {
            label: Span,
            range: Span,
            subjects: Vec<Entry<'s>>,
            /// Subject -> index in `subjects`.
            index: FxHashMap<Subject<'s>, usize>,
        },
    }
    let union = |x: Span, y: Span| Span::new(x.start.min(y.start), x.end.max(y.end));
    let mut top = Vec::new();
    let mut graphs: FxHashMap<GraphName, usize> = FxHashMap::default();
    for st in &a.parsed.statements {
        let Some((g, label)) = st.graph else {
            top.push(Top::Statement(st));
            continue;
        };
        // The subject as written: an IRI, or a blank node label.
        let (key, name) = match st.subject {
            Some((iri, span)) => (Subject::Iri(iri), span),
            None => {
                let first = tokenize(written(text, st.span))
                    .into_iter()
                    .find(|t| t.kind != Kind::Comment);
                let Some(t) = first.filter(|t| t.kind == Kind::BNode) else {
                    continue;
                };
                let span = Span::new(st.span.start + t.start, st.span.start + t.end);
                (Subject::Blank(written(text, span)), span)
            }
        };
        let i = *graphs.entry(g).or_insert_with(|| {
            top.push(Top::Graph {
                label,
                range: st.span,
                subjects: Vec::new(),
                index: FxHashMap::default(),
            });
            top.len() - 1
        });
        let Top::Graph {
            range,
            subjects,
            index,
            ..
        } = &mut top[i]
        else {
            unreachable!()
        };
        *range = union(*range, st.span);
        match index.get(&key) {
            Some(&k) => subjects[k].range = union(subjects[k].range, st.span),
            None => {
                index.insert(key, subjects.len());
                subjects.push(Entry {
                    st,
                    name,
                    range: st.span,
                });
            }
        }
    }
    top.into_iter()
        .filter_map(|t| match t {
            Top::Statement(st) => subject(st),
            Top::Graph {
                label,
                range,
                subjects,
                ..
            } => Some(DocumentSymbol {
                name: written(text, label).to_string(),
                detail: Some("graph".into()),
                kind: SymbolKind::NAMESPACE,
                tags: None,
                deprecated: None,
                range: a.range(enc, range),
                selection_range: a.range(enc, label),
                children: Some(
                    subjects
                        .into_iter()
                        .map(|e| {
                            let (kind, detail) = match &e.st.subject {
                                Some((iri, _)) => about(iri),
                                None => (SymbolKind::OBJECT, None),
                            };
                            DocumentSymbol {
                                name: written(text, e.name).to_string(),
                                detail,
                                kind,
                                tags: None,
                                deprecated: None,
                                range: a.range(enc, e.range),
                                selection_range: a.range(enc, e.name),
                                children: None,
                            }
                        })
                        .collect(),
                ),
            }),
        })
        .collect()
}

#[allow(deprecated)]
pub fn workspace_symbols(k: &Knowledge, enc: Encoding, query: &str) -> Vec<SymbolInformation> {
    let q = query.to_lowercase();
    let mut out = Vec::new();
    // Each description site is a symbol, named with that file's prefixes.
    let mut prefixes: FxHashMap<DocId, Scope> = FxHashMap::default();
    for iri in k.described_terms() {
        let label = k.label(&iri);
        let mut kind = None;
        for d in k.descriptions(&iri) {
            if d.source == Source::External {
                continue;
            }
            let a = d.analysis;
            let name = prefixes
                .entry(d.doc)
                .or_insert_with(|| Scope::whole(a))
                .write(&iri);
            if !q.is_empty()
                && !name.to_lowercase().contains(&q)
                && !label.is_some_and(|l| l.to_lowercase().contains(&q))
            {
                continue;
            }
            let Some(file) = uri(&a.uri) else {
                continue;
            };
            out.push(SymbolInformation {
                name,
                kind: *kind
                    .get_or_insert_with(|| kind_of(types_kind(&k.types(&iri)) | k.term_kind(&iri))),
                tags: None,
                deprecated: None,
                location: Location {
                    uri: file,
                    range: a.range(enc, d.spans[0]),
                },
                container_name: label.map(str::to_string),
            });
            if out.len() >= 500 {
                return out;
            }
        }
    }
    out
}

/// Whether only blanks precede `offset` on its line.
fn on_own_line(text: &str, offset: u32) -> bool {
    let offset = offset as usize;
    text[lines::line_start(text, offset)..offset]
        .trim()
        .is_empty()
}

pub fn folding_ranges(a: &Analysis) -> Vec<FoldingRange> {
    let line = |off: u32| a.position(Encoding::Utf8, off).line;
    let mut out = Vec::new();
    let mut push = |start: u32, end: u32, kind: Option<FoldingRangeKind>| {
        let (s, e) = (line(start), line(end));
        if e > s {
            out.push(FoldingRange {
                start_line: s,
                end_line: e,
                kind,
                ..Default::default()
            });
        }
    };
    for run in directive_runs(a) {
        let (first, last) = (&run.decls[0], &run.decls[run.decls.len() - 1]);
        push(
            first.span.start,
            last.span.end,
            Some(FoldingRangeKind::Imports),
        );
    }
    for st in &a.parsed.statements {
        push(st.span.start, st.span.end, None);
    }
    // Nested [ ], ( ), {| |}, << >> blocks and TriG graph blocks { }. When the closer starts its own line,
    // stop the fold one line earlier so the closer stays visible.
    let mut nested = Vec::new();
    let mut open: Vec<(Kind, u32)> = Vec::new();
    // Where the token before ends: a string of several lines ends below its start.
    let mut prev_end = 0;
    for t in a.tokens().iter().filter(|t| t.kind != Kind::Comment) {
        let closes = match t.kind {
            Kind::LBracket
            | Kind::LParen
            | Kind::LAnnotation
            | Kind::LTriple
            | Kind::LTripleTerm
            | Kind::LBrace => {
                open.push((t.kind, t.start));
                None
            }
            Kind::RBrace => Some(Kind::LBrace),
            Kind::RBracket => Some(Kind::LBracket),
            Kind::RParen => Some(Kind::LParen),
            Kind::RAnnotation => Some(Kind::LAnnotation),
            Kind::RTriple => Some(Kind::LTriple),
            Kind::RTripleTerm => Some(Kind::LTripleTerm),
            _ => None,
        };
        if let Some(opener) = closes
            && let Some(i) = open.iter().rposition(|(k, _)| *k == opener)
        {
            let (_, start) = open.remove(i);
            let here = line(t.start);
            let end_line = if here > line(prev_end) {
                here - 1
            } else {
                here
            };
            if end_line > line(start) {
                nested.push(FoldingRange {
                    start_line: line(start),
                    end_line,
                    ..Default::default()
                });
            }
        }
        prev_end = t.end;
    }
    // Runs of consecutive comment lines; a comment after code is not one.
    let mut run: Option<(u32, u32, u32)> = None; // (start, end, last line)
    for c in a.comments().filter(|c| on_own_line(&a.text, c.start)) {
        let l = line(c.start);
        run = match run {
            Some((s, _, last)) if l == last + 1 => Some((s, c.end, l)),
            Some((s, e, _)) => {
                push(s, e, Some(FoldingRangeKind::Comment));
                Some((c.start, c.end, l))
            }
            None => Some((c.start, c.end, l)),
        };
    }
    if let Some((s, e, _)) = run {
        push(s, e, Some(FoldingRangeKind::Comment));
    }
    out.extend(nested);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn analysis(uri: &str, text: &str) -> Analysis {
        Analysis::new(uri.into(), text, Arc::default(), true)
    }

    /// A type written two times is shown once.
    #[test]
    fn a_type_written_two_times_is_shown_once() {
        let a = analysis(
            "file:///t/doc.ttl",
            "@prefix ex: <http://example.org/> .\nex:alice a ex:Person .\nex:alice a ex:Person , ex:Agent .\n",
        );
        let details: Vec<Option<String>> = document_symbols(&a, Encoding::Utf16)
            .into_iter()
            .filter(|s| s.name == "ex:alice")
            .map(|s| s.detail)
            .collect();
        assert_eq!(details.len(), 2, "{details:?}");
        assert!(
            details
                .iter()
                .all(|d| d.as_deref() == Some("ex:Person, ex:Agent")),
            "{details:?}"
        );
    }

    /// B6: a kind comes from the RDF, RDFS, OWL and SHACL meta-classes and
    /// from `rdfs:subClassOf`, never from how a type's name ends.
    #[test]
    fn a_kind_comes_from_the_meta_class_not_from_a_name() {
        let uri = "file:///t/doc.ttl";
        let text = "@prefix ex: <http://example.org/> .\n\
                    @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                    ex:a a ex:BusinessClass .\n\
                    ex:b a ex:RentalProperty .\n\
                    ex:Puppy rdfs:subClassOf ex:Dog .\n\
                    ex:C a owl:Class .\n\
                    ex:p a owl:TransitiveProperty .\n\
                    ex:S a <http://www.w3.org/ns/shacl#NodeShape> .\n\
                    ex:T a <http://example.org/TestShape> .\n";
        let want = [
            ("ex:a", SymbolKind::OBJECT),
            ("ex:b", SymbolKind::OBJECT),
            ("ex:Puppy", SymbolKind::CLASS),
            ("ex:C", SymbolKind::CLASS),
            ("ex:p", SymbolKind::PROPERTY),
            ("ex:S", SymbolKind::INTERFACE),
            ("ex:T", SymbolKind::OBJECT),
        ];
        let a = Arc::new(analysis(uri, text));
        let outline: FxHashMap<String, SymbolKind> = document_symbols(&a, Encoding::Utf16)
            .into_iter()
            .map(|s| (s.name, s.kind))
            .collect();
        let mut k = Knowledge::default();
        k.set(uri, Source::Open, a);
        let workspace: FxHashMap<String, SymbolKind> = workspace_symbols(&k, Encoding::Utf16, "")
            .into_iter()
            .map(|s| (s.name, s.kind))
            .collect();
        for (name, kind) in want {
            assert_eq!(outline.get(name), Some(&kind), "outline: {name}");
            assert_eq!(workspace.get(name), Some(&kind), "workspace: {name}");
        }
    }

    fn comment_folds(text: &str) -> Vec<(u32, u32)> {
        folding_ranges(&analysis("file:///t/doc.ttl", text))
            .into_iter()
            .filter(|f| f.kind == Some(FoldingRangeKind::Comment))
            .map(|f| (f.start_line, f.end_line))
            .collect()
    }

    #[test]
    fn trailing_comments_do_not_fold() {
        // Own-line comments fold as a run; a comment after code is no part
        // of one, and does not join the run below it.
        let text = "# a\n# b\nex:s ex:p ex:o . # tail\n# c\nex:t ex:p ex:o . # tail\n# d\n# e\n";
        assert_eq!(comment_folds(text), vec![(0, 1), (5, 6)]);
        let only_trailing = "ex:s ex:p ex:o . # one\nex:t ex:p ex:o . # two\n";
        assert_eq!(comment_folds(only_trailing), vec![]);
        // A run keeps folding when its comments are indented.
        assert_eq!(
            comment_folds("  # a\n\t# b\nex:s ex:p ex:o .\n"),
            vec![(0, 1)]
        );
    }

    /// A lone `\r` ends a comment line as `\n` and `\r\n` do.
    #[test]
    fn cr_only_comment_lines_fold() {
        let text = "# a\n# b\nex:s ex:p ex:o . # tail\n# c\nex:t ex:p ex:o .\n  # d\n\t# e\n";
        for end in ["\n", "\r\n", "\r"] {
            let folds = comment_folds(&text.replace('\n', end));
            assert_eq!(folds, vec![(0, 1), (5, 6)], "{end:?}");
        }
    }

    /// A fold ends on the line of its closing bracket unless the bracket
    /// starts that line: after a string of several lines, it does not.
    #[test]
    fn a_closer_on_the_last_line_of_a_string_folds_to_that_line() {
        let nested = |text: &str| -> Vec<(u32, u32)> {
            folding_ranges(&analysis("file:///t/doc.ttl", text))
                .into_iter()
                .filter(|f| f.kind.is_none())
                .map(|f| (f.start_line, f.end_line))
                .collect()
        };
        // The statement, then the `[ ]` in it.
        let text = "<urn:s> <urn:p>\n  [ <urn:q>\n    \"\"\"a\n    b\"\"\" ] .\n";
        assert_eq!(nested(text), [(0, 3), (1, 3)]);
        // A bracket that starts its line stays visible.
        let text = "<urn:s> <urn:p>\n  [ <urn:q>\n    \"\"\"a\n    b\"\"\"\n  ] .\n";
        assert_eq!(nested(text), [(0, 4), (1, 3)]);
    }

    /// A1/S8/S8-6, A1/A4/A4-15: declarations on both sides of a statement
    /// fold as two runs, and the `prefixes` symbol covers the first run
    /// only; neither holds the statement between them.
    #[test]
    fn each_run_of_declarations_folds_alone() {
        let text = "@prefix a: <urn:a:> .\n<urn:s> <urn:p> 1 .\n@prefix b: <urn:b:> .\n";
        let a = analysis("file:///t/doc.ttl", text);
        let folds: Vec<(u32, u32)> = folding_ranges(&a)
            .iter()
            .map(|f| (f.start_line, f.end_line))
            .collect();
        assert!(
            folds.iter().all(|&(s, e)| !(s..=e).contains(&1)),
            "{folds:?}"
        );
        let symbols = document_symbols(&a, Encoding::Utf16);
        let prefixes = symbols.iter().find(|s| s.name == "prefixes").unwrap();
        assert_eq!(prefixes.range.end.line, 0, "{:?}", prefixes.range);
        assert_eq!(prefixes.detail.as_deref(), Some("2"));
        // Two runs of two lines each, with comments, `@base` and `VERSION`
        // inside a run, fold one by one.
        let text = "@prefix a: <urn:a:> .\n# why\n@base # here\n <urn:x> .\n<urn:s> <urn:p> 1 .\n@prefix b: <urn:b:> .\nVERSION \"1.2\"\n@prefix c: <urn:c:> .\n<urn:s> <urn:p> 2 .\n";
        let a = analysis("file:///t/doc.ttl", text);
        let imports: Vec<(u32, u32)> = folding_ranges(&a)
            .iter()
            .filter(|f| f.kind == Some(FoldingRangeKind::Imports))
            .map(|f| (f.start_line, f.end_line))
            .collect();
        assert_eq!(imports, [(5, 7)]);
    }

    /// Whether a comment starts its line is found from the line, not from
    /// the start of the file: twice the comment lines take about twice the
    /// time, also when they end at a lone `\r`.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_folding_cr_only_comments_is_linear() {
        let time = |n: usize| {
            let text: String = (0..n).map(|i| format!("# comment {i}\r")).collect();
            let a = analysis("file:///t/doc.ttl", &text);
            let run = || {
                let start = std::time::Instant::now();
                let folds = folding_ranges(&a);
                (start.elapsed(), folds.len())
            };
            let (took, folds) = (0..5).map(|_| run()).min().unwrap();
            assert_eq!(folds, 1);
            took.as_secs_f64() * 1e3
        };
        let (small, large) = (time(16_000), time(32_000));
        // 2.2 times, and 5 ms (as the other scaling tests) for a text that leaves a cache
        // the smaller one fits in; from the start of the file it is seconds.
        assert!(
            large <= 2.2 * small + 5.0,
            "16,000 lines {small:.2} ms, 32,000 lines {large:.2} ms"
        );
    }

    #[test]
    fn timing_the_outline_of_a_20000_graph_trig_file_is_quick() {
        let mut text = String::new();
        for i in 0..20_000 {
            text.push_str(&format!(
                "GRAPH <http://e.org/g{i}> {{ <http://e.org/s{i}> <http://e.org/p> <http://e.org/o> . }}\n"
            ));
        }
        let a = analysis("file:///t/big.trig", &text);
        assert_eq!(a.parsed.graphs.len(), 20_000);
        let start = std::time::Instant::now();
        let out = document_symbols(&a, Encoding::Utf16);
        let took = start.elapsed();
        assert_eq!(out.len(), 20_000);
        assert_eq!(out[7].children.as_ref().map(Vec::len), Some(1));
        // The 60 ms bound holds for the optimised build the tests run in. CI
        // runs this alone (the `timing_` step); a busy runner once took 60 ms
        // when other tests ran beside it.
        if !cfg!(debug_assertions) {
            assert!(took.as_millis() < 60, "took {took:?}");
        }
    }

    /// A4-20, the audit's input: one subject with N types, one per
    /// statement. Each symbol's detail is bounded, so the answer grows with
    /// the text: 11 MB for the 24 KB of N = 1,000 before, about 250 bytes a
    /// symbol (its name, detail and two ranges) now.
    #[test]
    fn the_outline_of_a_subject_with_many_types_stays_small() {
        let size = |n: usize| {
            let text: String = (0..n)
                .map(|i| format!("<urn:s> a <urn:C{i:04}> .\n"))
                .collect();
            let a = analysis("file:///t/doc.ttl", &text);
            let symbols = document_symbols(&a, Encoding::Utf16);
            assert_eq!(symbols.len(), n);
            assert_eq!(
                symbols[0].detail.as_deref(),
                Some(&*format!("urn:C0000, urn:C0001, urn:C0002, … (+{})", n - 3))
            );
            (text.len(), serde_json::to_string(&symbols).unwrap().len())
        };
        let (text, json) = size(1000);
        assert!(json < 300 * 1000, "{text} bytes of text, {json} of JSON");
        assert!(size(500).1 * 21 / 10 >= json);
    }

    /// Decision D7(d): the label, else the first three types and the number
    /// of the others.
    #[test]
    fn the_detail_is_the_label_else_three_types_and_a_count() {
        let detail = |types: usize, label: &str| {
            let list: Vec<String> = (1..=types).map(|i| format!("a:T{i}")).collect();
            let text = format!(
                "@prefix a: <http://example.org/> .\n\
                 @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                 a:s a {} {label}.\n",
                list.join(", ")
            );
            let a = analysis("file:///t/doc.ttl", &text);
            let symbols = document_symbols(&a, Encoding::Utf16);
            symbols
                .into_iter()
                .find(|s| s.name == "a:s")
                .unwrap()
                .detail
        };
        assert_eq!(detail(1, "").as_deref(), Some("a:T1"));
        assert_eq!(detail(3, "").as_deref(), Some("a:T1, a:T2, a:T3"));
        assert_eq!(detail(5, "").as_deref(), Some("a:T1, a:T2, a:T3, … (+2)"));
        assert_eq!(detail(5, "; rdfs:label \"S\" ").as_deref(), Some("S"));
    }

    /// A4-16: an N-Quads subject is one entry of its graph however it is
    /// spelt, named as first written.
    #[test]
    fn an_nquads_subject_is_listed_once_whatever_its_spelling() {
        let text = "<urn:a> <urn:p> \"1\" <urn:g> .\n\
                    <urn:\\u0061> <urn:q> \"2\" <urn:g> .\n\
                    _:b <urn:p> \"3\" <urn:g> .\n\
                    _:b <urn:q> \"4\" <urn:g> .\n";
        let a = analysis("file:///t/doc.nq", text);
        let symbols = document_symbols(&a, Encoding::Utf16);
        assert_eq!(symbols.len(), 1);
        let children: Vec<(String, u32)> = symbols[0]
            .children
            .iter()
            .flatten()
            .map(|c| (c.name.clone(), c.range.end.line))
            .collect();
        assert_eq!(
            children,
            [("<urn:a>".to_string(), 1), ("_:b".to_string(), 3)]
        );
    }

    /// S3-02: a JSON-LD node after `@graph` in the text stays outside the
    /// graph in the outline; the graph holds its own nodes.
    #[test]
    fn a_property_after_graph_stays_outside_the_graph_in_the_outline() {
        let text = r#"{"@context": {"ex": "http://example.org/"}, "@id": "ex:g", "@graph": [{"@id": "ex:a", "ex:p": 1}], "ex:creator": {"@id": "ex:n", "ex:name": "N"}}"#;
        let a = Analysis::with_syntax(
            "file:///t/doc.jsonld".into(),
            text,
            Arc::default(),
            true,
            Syntax::JsonLd,
        );
        let outline: Vec<(String, Vec<String>)> = document_symbols(&a, Encoding::Utf16)
            .into_iter()
            .map(|s| {
                let children = s.children.iter().flatten().map(|c| c.name.clone());
                (s.name, children.collect())
            })
            .collect();
        assert_eq!(
            outline,
            [
                ("ex:g".to_string(), vec!["ex:a".to_string()]),
                ("ex:n".to_string(), vec![])
            ]
        );
    }

    /// An empty nested `@graph`, first or last in its parent's, stays
    /// inside the parent in the outline when the statements are sorted.
    #[test]
    fn an_empty_nested_graph_stays_inside_its_parent_in_the_outline() {
        let outline = |items: &str| -> Vec<(String, Vec<String>)> {
            let text = format!(
                r#"{{"@context": {{"ex": "http://example.org/"}}, "@id": "ex:g", "@graph": [{items}], "ex:p": {{"@id": "ex:x", "ex:k": 2}}, "ex:q": {{"@id": "ex:y", "ex:k": 3}}}}"#
            );
            let a = Analysis::with_syntax(
                "file:///t/doc.jsonld".into(),
                &text,
                Arc::default(),
                true,
                Syntax::JsonLd,
            );
            document_symbols(&a, Encoding::Utf16)
                .into_iter()
                .map(|s| {
                    let children = s.children.iter().flatten().map(|c| c.name.clone());
                    (s.name, children.collect())
                })
                .collect()
        };
        let empty = r#"{"@id": "ex:empty", "@graph": []}"#;
        let node = r#"{"@id": "ex:a", "ex:k": 1}"#;
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for items in [format!("{empty}, {node}"), format!("{node}, {empty}")] {
            let got = outline(&items);
            assert_eq!(got.len(), 3, "{items}: {got:?}");
            assert_eq!(got[0], ("ex:g".into(), s(&["ex:a"])), "{items}: {got:?}");
            assert_eq!(
                (got[1].clone(), got[2].clone()),
                (("ex:x".into(), s(&[])), ("ex:y".into(), s(&[]))),
                "{items}: {got:?}"
            );
        }
        // Last in its parent, with nothing after the parent: the statements
        // are already in text order, and the empty graph is still nested.
        let text = format!(
            r#"{{"@context": {{"ex": "http://example.org/"}}, "@id": "ex:g", "@graph": [{node}, {empty}]}}"#
        );
        let a = Analysis::with_syntax(
            "file:///t/doc.jsonld".into(),
            &text,
            Arc::default(),
            true,
            Syntax::JsonLd,
        );
        let top: Vec<String> = document_symbols(&a, Encoding::Utf16)
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(top, s(&["ex:g"]), "{text}");
    }

    /// An RDF/XML document's outline names each subject by its IRI, not by
    /// the XML tag its span covers; its folds are on its lines.
    #[test]
    fn rdfxml_has_an_outline_and_folds() {
        use crate::features::rdfxml_fixture as fx;
        let a = fx::read("file:///w/onto.owl");
        let mut names: Vec<String> = document_symbols(&a, Encoding::Utf8)
            .into_iter()
            .map(|s| s.name)
            .collect();
        // A statement per XML tag, each with its subject.
        names.dedup();
        assert_eq!(names, ["http://example.org/A", "http://example.org/a"]);
        let folds: Vec<(u32, u32)> = folding_ranges(&a)
            .into_iter()
            .map(|f| (f.start_line, f.end_line))
            .collect();
        // Each statement is one tag: on one line, it does not fold (until
        // statements nest, with exact spans).
        let lines = fx::TEXT.lines().count() as u32;
        assert!(folds.iter().all(|&(s, e)| s < e && e < lines), "{folds:?}");
        // A tag over two lines folds.
        let text = "<?xml version=\"1.0\"?>\n\
            <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"\n\
            \x20        xmlns:ex=\"http://example.org/\">\n\
            \x20 <ex:A rdf:about=\"http://example.org/c\"\n\
            \x20       ex:q=\"v\"/>\n\
            </rdf:RDF>\n";
        let a = Analysis::with_syntax(
            "file:///w/onto.owl".into(),
            text,
            Arc::default(),
            true,
            Syntax::RdfXml,
        );
        assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
        let folds: Vec<(u32, u32)> = folding_ranges(&a)
            .into_iter()
            .map(|f| (f.start_line, f.end_line))
            .collect();
        assert_eq!(folds, [(3, 4)]);
        // Written references are named by their IRI too, with the prefixes
        // the document has.
        let a = fx::written("file:///w/onto.owl", fx::TURTLE);
        let names: Vec<String> = document_symbols(&a, Encoding::Utf8)
            .into_iter()
            .filter(|s| s.kind != SymbolKind::NAMESPACE)
            .map(|s| s.name)
            .collect();
        assert_eq!(names, ["ex:A", "ex:a"]);
    }
}
