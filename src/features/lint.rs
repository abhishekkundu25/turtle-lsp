//! Workspace lint: references to terms in the workspace's own namespaces that
//! nothing describes (code `undescribed-term`), usually typos.
//!
//! A ref to IRI *x* is flagged when *x*'s namespace is an own namespace (see
//! [`Knowledge::is_own_namespace`]) and no source describes *x*. Refs in
//! subject position are descriptions themselves and never flagged. With a
//! described term in the same namespace within a small edit distance the
//! diagnostic is a warning with a replace fix; otherwise information.

use crate::analysis::{Analysis, Encoding};
use crate::features::diagnostics::{SOURCE, TermUse, jsonld_spelling, no_colliding_keys};
use crate::features::prefixes::Sweep;
use crate::features::quickfix::FixData;
use crate::knowledge::{Knowledge, namespace_of};
use crate::syntax::{Form, Iri, IriKey, PrefixMap, Span, Syntax};
use crate::vocab::{EditBuf, NameTable};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};

pub(crate) const CODE: &str = "undescribed-term";

/// Whether `candidate` could be what the author meant by `local`: same case
/// of the first letter (`ex:Signal` the class and `ex:signal` the property are
/// different terms by convention), and not just different digits
/// (`ex:pump-12` is not a typo of `ex:pump-13`).
fn plausible(local: &str, candidate: &str) -> bool {
    let first_upper = |s: &str| s.chars().next().is_some_and(char::is_uppercase);
    fn letters(s: &str) -> impl Iterator<Item = char> + '_ {
        s.chars().filter(|c| !c.is_ascii_digit())
    }
    first_upper(local) == first_upper(candidate) && !letters(local).eq(letters(candidate))
}

/// The most "Did you mean" searches one document gets: each looks at every
/// described term of a namespace of similar length, so a document full of
/// near-misses to a large namespace would otherwise stall every keystroke.
/// Flagged terms past the cap are reported without a suggestion.
const MAX_SUGGESTION_SEARCHES: usize = 100;

/// The described terms of one namespace, to find the one nearest to a typo.
struct Candidates {
    /// Every candidate, in the order of `table`.
    terms: Vec<Iri>,
    table: NameTable,
    ns_len: usize,
}

impl Candidates {
    /// The terms of `ns` that some source describes.
    fn described(k: &Knowledge, ns: &str) -> Self {
        Self::of(ns, k.terms_in(ns).into_iter().filter(|t| k.is_described(t)))
    }

    fn of(ns: &str, terms: impl Iterator<Item = Iri>) -> Self {
        let terms: Vec<Iri> = terms
            .filter(|t| t.get(ns.len()..).is_some_and(|l| !l.is_empty()))
            .collect();
        let table = NameTable::new(terms.iter().map(|t| &t.as_str()[ns.len()..]));
        Candidates {
            terms,
            table,
            ns_len: ns.len(),
        }
    }

    /// The closest candidate to `local`: edit distance at most 2, at most 1
    /// for local names of 3 to 5 characters, and none for shorter ones
    /// (`ex:p` is not a typo of `ex:s`); ties to the shorter, then smaller,
    /// name.
    fn nearest(&self, local: &str, buf: &mut EditBuf) -> Option<Iri> {
        let max = Self::max_distance(local)?;
        let mut best: Option<(usize, usize, Iri)> = None;
        self.table.search(local, max, buf, |i, d| {
            let t = self.terms[i];
            let l = &t.as_str()[self.ns_len..];
            if !plausible(local, l) {
                return;
            }
            let key = (d, l.len(), t.as_str());
            if best.is_none_or(|b| key < (b.0, b.1, b.2.as_str())) {
                best = Some((d, l.len(), t));
            }
        });
        best.map(|(_, _, t)| t)
    }

    fn max_distance(local: &str) -> Option<usize> {
        match local.chars().count() {
            0..=2 => None,
            3..=5 => Some(1),
            _ => Some(2),
        }
    }
}

/// The "Did you mean" search of one diagnostics run: a candidate table per
/// namespace, built when the first flagged term of that namespace needs it,
/// and the searches left.
struct Suggester {
    tables: FxHashMap<String, Candidates>,
    buf: EditBuf,
    searches: usize,
}

impl Suggester {
    fn new() -> Self {
        Suggester {
            tables: FxHashMap::default(),
            buf: EditBuf::default(),
            searches: MAX_SUGGESTION_SEARCHES,
        }
    }

    fn suggest(&mut self, k: &Knowledge, ns: &str, local: &str) -> Option<Iri> {
        Candidates::max_distance(local)?;
        self.searches = self.searches.checked_sub(1)?;
        if !self.tables.contains_key(ns) {
            self.tables
                .insert(ns.to_string(), Candidates::described(k, ns));
        }
        self.tables[ns].nearest(local, &mut self.buf)
    }
}

/// A local name that can be written after `prefix:` without escapes.
fn plain_local(l: &str) -> bool {
    !l.is_empty()
        && !l.ends_with('.')
        && !l.starts_with(['-', '.'])
        && l.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Predicates whose objects name whole ontologies (or versions of them),
/// which are resolved as imports, not described term by term.
const ONTOLOGY_LINKS: &[&str] = &[
    "imports",
    "versionIRI",
    "priorVersion",
    "backwardCompatibleWith",
    "incompatibleWith",
];

fn ontology_objects(a: &Analysis) -> FxHashSet<u32> {
    a.parsed
        .triples
        .iter()
        .filter(|t| {
            t.p.strip_prefix(OWL)
                .is_some_and(|l| ONTOLOGY_LINKS.contains(&l))
        })
        .map(|t| t.o_span.start)
        .collect()
}

const OWL: &str = "http://www.w3.org/2002/07/owl#";

pub(crate) fn undescribed_terms(a: &Analysis, k: &Knowledge, enc: Encoding) -> Vec<Diagnostic> {
    let mut ontologies: Option<FxHashSet<u32>> = None;
    let mut prefixes = None;
    let mut scope = None;
    let uses = a
        .parsed
        .refs
        .iter()
        .filter(|r| !r.role.is_subject())
        .filter_map(|r| match r.form {
            // The text at an anchor is not the term: nothing to report it at.
            Form::A | Form::Anchor => None,
            Form::PName { prefix_len } => Some(TermUse {
                span: r.span,
                iri: r.iri,
                prefix: a
                    .text
                    .get(r.span.start as usize..(r.span.start + prefix_len) as usize),
                bare: None,
            }),
            Form::Iri => Some(TermUse {
                span: r.span,
                iri: r.iri,
                prefix: None,
                bare: None,
            }),
        });
    // How a suggestion is spelt: with the prefixes in scope at the use (in
    // RDF/XML, which records no declarations, those its qualified names
    // expand with), and whether a full IRI is a JSON-LD string or a bare
    // attribute value.
    let (jsonld, xml) = match a.parsed.syntax {
        Syntax::JsonLd => (true, false),
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads => (false, false),
        // Its prefixes are the XML namespaces of its qualified names.
        Syntax::RdfXml => (true, true),
        // Its names are written as in Turtle: `pfx:local` or `<…>`.
        Syntax::OwlFunctional | Syntax::OwlXml => (false, false),
    };
    let mut found = undescribed_written(
        uses,
        &a.text,
        k,
        |span| {
            ontologies
                .get_or_insert_with(|| ontology_objects(a))
                .contains(&span.start)
        },
        |p, span| {
            if xml {
                prefixes
                    .get_or_insert_with(|| jsonld_prefixes(a))
                    .get(p)
                    .cloned()
            } else if jsonld {
                // `full` spells it in the context at the use.
                None
            } else {
                let scope = scope.get_or_insert_with(|| Sweep::new(a));
                scope.at(span.start).get(p).cloned()
            }
        },
        |span| a.range(enc, span),
        |u, s| {
            if xml {
                Some(s.to_string())
            } else if jsonld {
                let bare = a.text.get(u.span.start as usize..u.span.end as usize);
                jsonld_spelling(a, &TermUse { bare, ..*u }, s)
            } else {
                Some(format!("<{s}>"))
            }
        },
    );
    // No fix edits RDF/XML (only a rename and completion do): the
    // suggestion stays in the message, with no fix to apply.
    if !super::writes(a.parsed.syntax) {
        for d in &mut found {
            d.data = None;
        }
    } else if jsonld {
        let span = |r: Range| Some(Span::new(a.offset(enc, r.start)?, a.offset(enc, r.end)?));
        let spans: Vec<_> = found.iter().map(|d| span(d.range)).collect();
        let found = spans.into_iter().zip(&mut found);
        no_colliding_keys(a, found.filter_map(|(s, d)| Some((s?, d))));
    }
    found
}

/// The prefixes a JSON-LD document uses, from its compact IRIs: each
/// `prefix:local` it writes expands to the prefix's IRI followed by `local`.
/// (Its prefixes live in `@context`, not in the parse's prefix list.)
pub(crate) fn jsonld_prefixes(a: &Analysis) -> PrefixMap {
    let mut out = PrefixMap::default();
    for r in &a.parsed.refs {
        let Form::PName { prefix_len } = r.form else {
            continue;
        };
        let Some(written) = a.text.get(r.span.start as usize..r.span.end as usize) else {
            continue;
        };
        let (Some(prefix), Some(local)) = (
            written.get(..prefix_len as usize),
            written.get(prefix_len as usize + 1..),
        ) else {
            continue;
        };
        if !out.contains_key(prefix)
            && let Some(ns) = r.iri.strip_suffix(local)
        {
            out.insert(prefix.to_string(), ns.to_string());
        }
    }
    out
}

/// The `undescribed-term` diagnostics for `uses` (the document decides which
/// of its IRIs count: RDF documents leave out subjects, which describe).
/// `skip` leaves out a flagged use by its span, `namespace` resolves a
/// written prefix name, `range` maps a span. Shared by RDF and SPARQL
/// documents.
pub(crate) fn undescribed<'a, K>(
    uses: impl Iterator<Item = TermUse<'a, K>>,
    text: &str,
    k: &Knowledge,
    skip: impl FnMut(Span) -> bool,
    mut namespace: impl FnMut(&str) -> Option<String>,
    range: impl Fn(Span) -> Range,
) -> Vec<Diagnostic>
where
    K: std::ops::Deref<Target = str> + IriKey + Copy + Eq + std::hash::Hash,
{
    undescribed_written(
        uses,
        text,
        k,
        skip,
        |p, _| namespace(p),
        range,
        |_, s| Some(format!("<{s}>")),
    )
}

/// [`undescribed`], where `namespace` resolves a prefix name at a use's
/// span and `full(use, suggestion)` writes a suggestion that no prefix
/// shortens in place of the use; `None` attaches no fix.
#[allow(clippy::too_many_arguments)]
fn undescribed_written<'a, K>(
    uses: impl Iterator<Item = TermUse<'a, K>>,
    text: &str,
    k: &Knowledge,
    mut skip: impl FnMut(Span) -> bool,
    mut namespace: impl FnMut(&str, Span) -> Option<String>,
    range: impl Fn(Span) -> Range,
    full: impl Fn(&TermUse<'a, K>, &str) -> Option<String>,
) -> Vec<Diagnostic>
where
    K: std::ops::Deref<Target = str> + IriKey + Copy + Eq + std::hash::Hash,
{
    let mut out = Vec::new();
    // Per IRI: None = fine, Some(suggestion) = flagged.
    let mut verdicts: FxHashMap<K, Option<Option<Iri>>> = FxHashMap::default();
    let mut suggester = Suggester::new();
    for u in uses {
        let verdict = *verdicts.entry(u.iri).or_insert_with(|| {
            let ns = namespace_of(&u.iri);
            let flagged =
                ns.len() < u.iri.len() && !k.is_described(&u.iri) && k.is_own_namespace(ns);
            flagged.then(|| suggester.suggest(k, ns, &u.iri[ns.len()..]))
        });
        let Some(suggestion) = verdict else { continue };
        if skip(u.span) {
            continue;
        }
        let written = text
            .get(u.span.start as usize..u.span.end as usize)
            .unwrap_or_default();
        let mut d = Diagnostic {
            range: range(u.span),
            severity: Some(DiagnosticSeverity::INFORMATION),
            code: Some(NumberOrString::String(CODE.to_string())),
            source: Some(SOURCE.to_string()),
            message: format!("'{written}' is not described anywhere in the workspace"),
            ..Default::default()
        };
        if let Some(s) = suggestion {
            let pname = u.prefix.and_then(|prefix| {
                namespace(prefix, u.span)
                    .and_then(|ns| s.strip_prefix(ns.as_str()).map(str::to_string))
                    .filter(|l| plain_local(l))
                    .map(|l| format!("{prefix}:{l}"))
            });
            let replacement = pname.or_else(|| full(&u, &s));
            d.severity = Some(DiagnosticSeverity::WARNING);
            let shown = replacement.as_deref().unwrap_or(&s);
            d.message.push_str(&format!(". Did you mean '{shown}'?"));
            if let Some(replace) = replacement {
                let was = written.to_string();
                FixData::Replace { replace, was }.attach(&mut d);
            }
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocab::{VOCABS, edit_distance};

    const NS: &str = "http://example.org/ns#";

    /// The search as it was written before the candidate table: every
    /// candidate, a distance each, no pruning.
    fn unpruned(locals: &[String], local: &str) -> Option<Iri> {
        let max = match local.chars().count() {
            0..=2 => return None,
            3..=5 => 1,
            _ => 2,
        };
        let lower = local.to_lowercase();
        locals
            .iter()
            .filter_map(|l| {
                if l.is_empty() || !plausible(local, l) {
                    return None;
                }
                let d = edit_distance(&lower, &l.to_lowercase());
                (d <= max).then_some((d, l.len(), Iri::intern(&format!("{NS}{l}"))))
            })
            .min_by(|x, y| (x.0, x.1, x.2.as_str()).cmp(&(y.0, y.1, y.2.as_str())))
            .map(|(_, _, t)| t)
    }

    #[test]
    fn suggestions_match_the_unpruned_search() {
        let mut locals: Vec<String> = ["foaf", "schema", "skos"]
            .iter()
            .flat_map(|p| VOCABS.by_prefix(p).unwrap().terms().iter().step_by(3))
            .map(|t| t.local.clone())
            .collect();
        locals.extend(
            [
                "pump-12",
                "pump-13",
                "Pump12",
                "Étiquette",
                "étiquette2",
                "fillsPosition",
            ]
            .map(str::to_string),
        );
        let table = Candidates::of(NS, locals.iter().map(|l| Iri::intern(&format!("{NS}{l}"))));
        let mut buf = EditBuf::default();
        let mut probes = vec![
            "pump-14".to_string(),
            "pump-12".to_string(),
            "ETIQUETTE".to_string(),
            "fillsPositon".to_string(),
            "ab".to_string(),
            "nmae".to_string(),
        ];
        for l in locals.iter().step_by(5) {
            probes.push(format!("{l}x"));
            probes.push(l.chars().skip(1).collect());
            probes.push(l.chars().rev().collect());
            probes.push(l.to_uppercase());
            probes.push(format!("{l}zz"));
        }
        let mut found = 0;
        for probe in &probes {
            let got = table.nearest(probe, &mut buf);
            assert_eq!(got, unpruned(&locals, probe), "{probe}");
            found += usize::from(got.is_some());
        }
        assert!(found > probes.len() / 4, "{found} of {}", probes.len());
    }

    #[test]
    fn plausible_ignores_digits_and_needs_the_same_case() {
        assert!(plausible("fillsPositon", "fillsPosition"));
        assert!(!plausible("pump-12", "pump-13"));
        assert!(!plausible("signal", "Signal"));
        assert!(plausible("pump12x", "pump13"));
    }

    #[test]
    fn past_the_cap_a_flagged_term_gets_no_search() {
        let mut s = Suggester::new();
        s.searches = 1;
        let ns = "http://example.org/cap#";
        let k = Knowledge::default();
        // Nothing is described, so there is no answer, but the search ran.
        assert_eq!(s.suggest(&k, ns, "colour"), None);
        assert_eq!(s.searches, 0);
        assert!(s.tables.contains_key(ns));
        // A name too short for a suggestion costs nothing.
        let mut s = Suggester::new();
        assert_eq!(s.suggest(&k, ns, "ab"), None);
        assert_eq!(s.searches, MAX_SUGGESTION_SEARCHES);
    }

    /// A suggestion is written with the prefix declaration that holds at
    /// the use, not with a later one for the same name.
    #[test]
    fn a_suggestion_is_written_with_the_prefix_in_scope() {
        use crate::knowledge::Source;
        use std::sync::Arc;
        let mut vocab = String::from("@prefix ex: <http://one/> .\nex:p ex:p \"x\" .\n");
        for t in [
            "alpha", "beta", "gamma", "delta", "kappa", "omega", "sigma", "theta",
        ] {
            vocab.push_str(&format!("ex:{t} ex:p \"x\" .\n"));
        }
        let mut k = Knowledge::default();
        let v = Analysis::new("file:///w/vocab.ttl".into(), &vocab, Arc::default(), false);
        k.set("file:///w/vocab.ttl", Source::Disk, Arc::new(v));
        let text = "@prefix ex: <http://one/> .\n<http://e/x> ex:beta ex:alpah .\n\
                    @prefix ex: <http://two/> .\n";
        let a = Arc::new(Analysis::new(
            "file:///w/a.ttl".into(),
            text,
            Arc::default(),
            true,
        ));
        k.set("file:///w/a.ttl", Source::Open, a.clone());
        let found: Vec<_> = undescribed_terms(&a, &k, Encoding::Utf8)
            .into_iter()
            .map(|d| d.message)
            .collect();
        assert_eq!(
            found,
            ["'ex:alpah' is not described anywhere in the workspace. Did you mean 'ex:alpha'?"]
        );
    }

    /// In JSON-LD too: the prefix of the context at the use, not the one
    /// a compact IRI written earlier used.
    #[test]
    fn a_jsonld_suggestion_is_written_with_the_context_at_the_use() {
        use crate::knowledge::Source;
        use std::sync::Arc;
        let mut vocab = String::from("@prefix ex: <http://one/> .\nex:p ex:p \"x\" .\n");
        for t in [
            "alpha", "beta", "gamma", "delta", "kappa", "omega", "sigma", "theta",
        ] {
            vocab.push_str(&format!("ex:{t} ex:p \"x\" .\n"));
        }
        let mut k = Knowledge::default();
        let v = Analysis::new("file:///w/vocab.ttl".into(), &vocab, Arc::default(), false);
        k.set("file:///w/vocab.ttl", Source::Disk, Arc::new(v));
        let text = r#"{"@context":{"ex":"http://two/"},"@id":"http://e/x","ex:q":"1",
  "http://e/p":{"@context":{"ex":"http://one/"},"ex:alpah":"y"}}"#;
        let a = Arc::new(Analysis::new(
            "file:///w/a.jsonld".into(),
            text,
            Arc::default(),
            true,
        ));
        k.set("file:///w/a.jsonld", Source::Open, a.clone());
        let found: Vec<_> = undescribed_terms(&a, &k, Encoding::Utf8)
            .into_iter()
            .map(|d| d.message)
            .collect();
        assert_eq!(
            found,
            ["'ex:alpah' is not described anywhere in the workspace. Did you mean 'ex:alpha'?"]
        );
    }

    /// `undescribed-term` runs on RDF/XML (decision 8), its suggestion in
    /// the message and spelt as the text spells the term (a qualified name
    /// in the XML namespace in scope, else the IRI as an attribute value
    /// holds it), with no fix: no fix edits RDF/XML.
    #[test]
    fn rdfxml_gets_undescribed_terms_with_no_fix() {
        use crate::features::rdfxml_fixture as fx;
        use crate::knowledge::Source;
        let described = "@prefix ex: <http://example.org/> .\n\
            ex:C a ex:C . ex:Pump a ex:C . ex:Valve a ex:C . ex:Tank a ex:C .\n\
            ex:Gear a ex:C . ex:Belt a ex:C .\n";
        let uses = "@prefix ex: <http://example.org/> .\nex:x a ex:Pmup .\n";
        let found = |a: Analysis| {
            let a = std::sync::Arc::new(a);
            let mut k = Knowledge::default();
            let d = Analysis::new(
                "file:///w/d.ttl".into(),
                described,
                Default::default(),
                true,
            );
            k.set("file:///w/d.ttl", Source::Open, std::sync::Arc::new(d));
            k.set(&a.uri.clone(), Source::Open, a.clone());
            undescribed_terms(&a, &k, Encoding::Utf8)
                .into_iter()
                .map(|d| (d.message, d.data.is_some()))
                .collect::<Vec<_>>()
        };
        let uri = "file:///w/onto.owl";
        let turtle =
            Analysis::with_syntax(uri.into(), uses, Default::default(), true, Syntax::Turtle);
        let did = "'ex:Pmup' is not described anywhere in the workspace. Did you mean 'ex:Pump'?";
        assert_eq!(found(turtle), [(did.to_string(), true)]);
        assert_eq!(found(fx::written(uri, uses)), [(did.to_string(), false)]);
        let xml = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n\
            \x20 <ex:Pmup rdf:about=\"http://example.org/x\"/>\n\
            \x20 <rdf:Description rdf:about=\"http://example.org/y\">\n\
            \x20   <rdf:type rdf:resource=\"http://example.org/Valv\"/>\n\
            \x20 </rdf:Description>\n\
            </rdf:RDF>\n";
        let read = Analysis::with_syntax(uri.into(), xml, Default::default(), true, Syntax::RdfXml);
        assert!(read.parsed.errors.is_empty(), "{:?}", read.parsed.errors);
        assert_eq!(
            found(read),
            [
                (did.to_string(), false),
                (
                    "'http://example.org/Valv' is not described anywhere in the workspace. \
                     Did you mean 'http://example.org/Valve'?"
                        .to_string(),
                    false
                ),
            ]
        );
    }

    /// The `undescribed-term` fixes of a JSON-LD document pass the checks
    /// the `unknown-term` ones do: no fix writes a key its object has
    /// already (the reader keeps one member per key, so a value is lost),
    /// and each writes a string that reads back as its suggestion in the
    /// context at the use (a term of the context may take the word).
    #[test]
    fn jsonld_undescribed_fixes_keep_every_key_and_read_back() {
        use crate::knowledge::Source;
        use std::sync::Arc;
        let mut vocab = String::from("@prefix ex: <http://example.org/> .\n");
        for t in ["name", "label", "city", "alpha", "beta", "gamma"] {
            vocab.push_str(&format!("ex:{t} ex:name \"x\" .\n"));
        }
        let fixes = |text: &str| {
            let mut k = Knowledge::default();
            let v = Analysis::new("file:///w/vocab.ttl".into(), &vocab, Arc::default(), false);
            k.set("file:///w/vocab.ttl", Source::Disk, Arc::new(v));
            let a = Arc::new(Analysis::new(
                "file:///w/a.jsonld".into(),
                text,
                Arc::default(),
                true,
            ));
            k.set("file:///w/a.jsonld", Source::Open, a.clone());
            undescribed_terms(&a, &k, Encoding::Utf8)
                .into_iter()
                .map(|d| match FixData::of(&d) {
                    Some(FixData::Replace { replace, .. }) => Some(replace),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let vocab_ctx = r#""@context":{"@vocab":"http://example.org/"}"#;
        assert_eq!(
            fixes(&format!(
                r#"{{{vocab_ctx},"@id":"http://example.org/a","nam":"first","name":"second"}}"#
            )),
            [None],
            "a fix writing a key the object has"
        );
        assert_eq!(
            fixes(
                r#"{"@context":{"@vocab":"http://example.org/","label":"http://other.org/wrong"},"@id":"http://example.org/b","labl":"hello"}"#
            ),
            [Some("http://example.org/label".to_string())],
            "a term of the context takes the word"
        );
        // Still the short spelling when it reads back.
        assert_eq!(
            fixes(&format!(
                r#"{{{vocab_ctx},"@id":"http://example.org/c","labl":"hello"}}"#
            )),
            [Some("label".to_string())]
        );
    }
}
