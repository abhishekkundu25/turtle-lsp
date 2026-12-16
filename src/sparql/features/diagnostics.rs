//! A SPARQL document's diagnostics as the server publishes them: the
//! document's own checks ([`crate::sparql::Document::diagnostics`]: syntax,
//! prefixes, unbound projections), then the knowledge-based lints on
//! [`crate::sparql::Structure::refs`], with the Turtle logic and wording
//! (`features::diagnostics` and `features::lint`).

use crate::analysis::{Encoding, SparqlAnalysis};
use crate::features::diagnostics::{Options, SOURCE, TermUse, own_deprecations, vocabulary_terms};
use crate::features::lint;
use crate::features::prefixes::Sweep;
use crate::features::quickfix::{PrefixCandidate, add_prefix_note, prefix_candidates};
use crate::knowledge::Knowledge;
use crate::sparql::{Form, Level, TermRole};
use crate::syntax::Span;
use lsp_types::*;
use rustc_hash::FxHashMap;

/// Every diagnostic of `q`:
/// - the document's own, with their codes and levels; `unused-prefix` and
///   `duplicate-prefix` tagged unnecessary; `undeclared-prefix` extended as
///   in Turtle with the namespace to add, written `(add PREFIX foaf: <ns>)`,
///   and the candidates in `data` for the quick fixes;
/// - `unknown-term` and `deprecated-term` for vocabulary terms, and
///   `deprecated-term` for the workspace's own deprecated terms;
/// - `undescribed-term` when `opts.lint_undescribed_terms` is on.
pub(crate) fn diagnostics(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    opts: &Options,
) -> Vec<Diagnostic> {
    let text = q.text();
    let mk = |span: Span, severity, code: &str, message: String| Diagnostic {
        range: q.range(enc, span),
        severity: Some(severity),
        code: Some(NumberOrString::String(code.to_string())),
        source: Some(SOURCE.to_string()),
        message,
        ..Default::default()
    };
    let mut out = Vec::new();
    let mut candidates: FxHashMap<&str, Vec<PrefixCandidate>> = FxHashMap::default();
    for d in q.doc.diagnostics() {
        let severity = match d.level {
            Level::Error => DiagnosticSeverity::ERROR,
            Level::Warning => DiagnosticSeverity::WARNING,
            Level::Hint => DiagnosticSeverity::HINT,
        };
        let mut lsp = mk(d.span, severity, d.code, d.message.clone());
        match d.code {
            "unused-prefix" | "duplicate-prefix" => {
                lsp.tags = Some(vec![DiagnosticTag::UNNECESSARY]);
            }
            "undeclared-prefix" => {
                // Reported on the prefixed name: its prefix is up to the colon.
                let written = text
                    .get(d.span.start as usize..d.span.end as usize)
                    .unwrap_or_default();
                let name = written.split_once(':').map_or(written, |(p, _)| p);
                let cands = candidates
                    .entry(name)
                    .or_insert_with(|| prefix_candidates(name, k));
                add_prefix_note(&mut lsp, name, cands, "PREFIX");
            }
            _ => {}
        }
        out.push(lsp);
    }

    let refs = &q.doc.structure().refs;
    // The uses of terms; with `graphs`, the names of graphs and services
    // too.
    let uses = |graphs: bool| {
        let refs = refs
            .iter()
            .filter(move |r| graphs || r.role != TermRole::Graph);
        refs.filter_map(|r| {
            let iri = r.iri.as_deref()?;
            let prefix = match r.form {
                Form::A => return None,
                Form::PName { prefix_len } => {
                    text.get(r.span.start as usize..(r.span.start + prefix_len) as usize)
                }
                Form::Iri => None,
            };
            Some(TermUse {
                span: r.span,
                iri,
                prefix,
                bare: None,
            })
        })
    };
    // A query only uses terms: none of its refs describes one.
    let mut own = Vec::new();
    let warned = own_deprecations(uses(true), text, k, &mk, &mut own);
    vocabulary_terms(uses(true), text, k, &warned, &mk, &mut out);
    out.append(&mut own);

    if opts.lint_undescribed_terms {
        // The uses between two `PREFIX` lines share their scope (an update
        // has a prologue per operation): each run of them is checked with
        // the prefixes in scope there, in one walk in text order.
        let prefixes = &q.doc.structure().prefixes;
        let run = |s: Span| prefixes.partition_point(|p| p.span.end <= s.start);
        let mut sweep = Sweep::query(q);
        // A graph name, a SERVICE endpoint or a LOAD source is no term.
        let mut uses = uses(false).peekable();
        while let Some(at) = uses.peek().map(|u| u.span) {
            let i = run(at);
            let scope = sweep.at(at.start);
            out.extend(lint::undescribed(
                std::iter::from_fn(|| uses.next_if(|u| run(u.span) == i)),
                text,
                k,
                |_| false,
                |name| scope.get(name).cloned(),
                |span| q.range(enc, span),
            ));
            // The run's uses are behind, also those the lint did not read.
            while uses.next_if(|u| run(u.span) == i).is_some() {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Analysis;
    use crate::knowledge::Source;
    use std::sync::Arc;

    /// A suggestion is written with the prefix line that holds at the use,
    /// not with a later one for the same name.
    #[test]
    fn a_suggestion_is_written_with_the_prefix_line_in_scope() {
        let mut vocab = String::from("@prefix ex: <http://one/> .\nex:p ex:p \"x\" .\n");
        for t in [
            "alpha", "beta", "gamma", "delta", "kappa", "omega", "sigma", "theta",
        ] {
            vocab.push_str(&format!("ex:{t} ex:p \"x\" .\n"));
        }
        let v = Analysis::new("file:///w/vocab.ttl".into(), &vocab, Arc::default(), false);
        let mut k = Knowledge::default();
        k.set("file:///w/vocab.ttl", Source::Disk, Arc::new(v));
        let text = "PREFIX ex: <http://one/>\nINSERT DATA { ex:alpha ex:p ex:alpah } ;\n\
                    PREFIX ex: <http://two/>\nINSERT DATA { ex:a ex:b ex:c }\n";
        let q = SparqlAnalysis::new("file:///w/q.ru".into(), text, Arc::default());
        let got: Vec<_> = diagnostics(&q, &k, Encoding::Utf8, &Options::default())
            .into_iter()
            .filter(|d| d.code == Some(NumberOrString::String("undescribed-term".into())))
            .collect();
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(
            got[0].message.ends_with("Did you mean 'ex:alpha'?"),
            "{}",
            got[0].message
        );
    }

    /// A1/S2/S2-1: an update with its own `PREFIX` line before each
    /// operation is checked in one walk: N and 2N operations (N = 1,000)
    /// take about twice the time. Short runs, the best of seven each; at
    /// most 2.2 times plus 5 ms, as the other scaling tests.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_an_update_with_a_prologue_per_operation_is_linear() {
        let time = |n: usize| {
            let text: String = (0..n)
                .map(|i| {
                    format!("PREFIX ex: <http://example.org/>\nINSERT DATA {{ ex:a ex:b {i} }} ;\n")
                })
                .collect();
            let q = SparqlAnalysis::new("file:///w/u.ru".into(), &text, Arc::default());
            let k = Knowledge::default();
            let run = || {
                let t = std::time::Instant::now();
                let got = diagnostics(&q, &k, Encoding::Utf8, &Options::default());
                (t.elapsed(), got.len())
            };
            let (took, found) = (0..7).map(|_| run()).min().unwrap();
            assert_eq!(
                found,
                n - 1,
                "a duplicate-prefix hint per line but the first"
            );
            took.as_secs_f64() * 1e3
        };
        let (small, large) = (time(1_000), time(2_000));
        assert!(
            large <= 2.2 * small + 5.0,
            "1,000 operations {small:.2} ms, 2,000 {large:.2} ms"
        );
    }

    /// B1/S2/S2b-6: a graph name, a SERVICE endpoint and a LOAD source
    /// name a graph or a service, not a term: no `undescribed-term` for
    /// them, in the project's own namespace; a term in a triple pattern
    /// still gets one.
    #[test]
    fn a_graph_name_is_no_undescribed_term() {
        let v = Analysis::new(
            "file:///w/vocab.ttl".into(),
            "@prefix ex: <http://example.org/> .\nex:a ex:a \"x\" .\nex:b ex:a \"x\" .\nex:c ex:a \"x\" .\n",
            Arc::default(),
            false,
        );
        let mut k = Knowledge::default();
        k.set("file:///w/vocab.ttl", Source::Disk, Arc::new(v));
        let undescribed = |text: &str| -> Vec<String> {
            let q = SparqlAnalysis::new("file:///w/q.ru".into(), text, Arc::default());
            diagnostics(&q, &k, Encoding::Utf8, &Options::default())
                .into_iter()
                .filter(|d| d.code == Some(NumberOrString::String("undescribed-term".into())))
                .map(|d| {
                    let (s, e) = (d.range.start.character, d.range.end.character);
                    let line = text.lines().nth(d.range.start.line as usize).unwrap();
                    line[s as usize..e as usize].to_string()
                })
                .collect()
        };
        let text = "PREFIX ex: <http://example.org/>\nSELECT * { GRAPH ex:g { ?s ex:q ?o } SERVICE <http://example.org/sparql> { } }\n";
        assert_eq!(undescribed(text), ["ex:q"]);
        let text =
            "PREFIX ex: <http://example.org/>\nLOAD <http://example.org/x> INTO GRAPH ex:g2\n";
        assert_eq!(undescribed(text), Vec::<String>::new());
    }

    #[test]
    fn a_query_use_of_an_own_deprecated_term_is_a_warning() {
        let v = Analysis::new(
            "file:///w/vocab.ttl".into(),
            "@prefix ex: <http://ex.org/> .\n\
             ex:old <http://www.w3.org/2002/07/owl#deprecated> true .\n",
            Arc::default(),
            false,
        );
        let mut k = Knowledge::default();
        k.set("file:///w/vocab.ttl", Source::Disk, Arc::new(v));
        let text = "PREFIX ex: <http://ex.org/>\nSELECT * WHERE { ex:old ex:p ?o }\n";
        let q = SparqlAnalysis::new("file:///w/q.rq".into(), text, Arc::default());
        let got: Vec<_> = diagnostics(&q, &k, Encoding::Utf8, &Options::default())
            .into_iter()
            .filter(|d| d.code == Some(NumberOrString::String("deprecated-term".into())))
            .collect();
        // Subject position too: a query describes nothing.
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(got[0].tags, Some(vec![DiagnosticTag::DEPRECATED]));
        assert_eq!(
            got[0].message,
            "'ex:old' is deprecated: the workspace marks it owl:deprecated"
        );
        assert_eq!(got[0].range.start, Position::new(1, 17));
    }
}
