//! SHACL-SPARQL query lint: each `sh:select` / `sh:ask` literal is parsed with
//! the prefixes its node declares through `sh:prefixes` (the `sh:declare`
//! entries of those nodes and the ontologies they `owl:imports`, found in
//! this document or where the workspace describes them). Reported on the literal: syntax errors at the parser's
//! position, undeclared prefixes, and the constructs the specification
//! forbids in queries with pre-bound variables (MINUS, VALUES, SERVICE,
//! `AS ?var` for a pre-bound variable, subqueries that drop one).
//!
//! SPARQL-based targets have no pre-bound `$this`, so only their syntax and
//! prefixes are checked.

use super::Finding;
use crate::analysis::Analysis;
use crate::features::embedded::{self, Lit, Queries};
use crate::knowledge::Knowledge;
use crate::shacl::sparql::{Role, restrictions};
use crate::shacl::vocab;
use crate::sparql::lexer::{self, Token, TokenKind};
use crate::sparql::spargebra_input::{parser_with, text_for_spargebra};
use crate::sparql::validate::{self, ErrorAt, ErrorKind};
use crate::syntax::{Node, Span};
use rustc_hash::{FxHashMap, FxHashSet};
use spargebra::{Query, SparqlParser};

pub(crate) const SYNTAX: &str = "shacl-sparql-syntax";
pub(crate) const PREFIX: &str = "shacl-sparql-prefix";
pub(crate) const UNSUPPORTED: &str = "shacl-sparql-unsupported";

pub(super) fn lint(a: &Analysis, k: &Knowledge, out: &mut Vec<Finding>) {
    let v = vocab::get();
    let triples = &a.parsed.triples;
    let Some(mut qs) = Queries::new(a, k) else {
        return;
    };
    let queries: Vec<usize> = qs
        .triples
        .iter()
        .map(|&i| i as usize)
        .filter(|&i| embedded::is_select_or_ask(triples[i].p))
        .collect();
    if queries.is_empty() {
        return;
    }

    // Nodes used as validators (with their components) and as targets.
    let mut components: FxHashMap<&Node, Vec<&Node>> = FxHashMap::default();
    let mut targets: FxHashSet<&Node> = FxHashSet::default();
    let mut validators: FxHashSet<&Node> = FxHashSet::default();
    for t in triples {
        if v.is_validator(t.p) {
            components.entry(&t.o).or_default().push(&t.s);
        } else if t.p == v.target {
            targets.insert(&t.o);
        } else if t.p == v.rdf_type
            && let Node::Iri(c) = &t.o
        {
            if *c == v.sparql_target || *c == v.sparql_target_type {
                targets.insert(&t.s);
            } else if *c == v.ask_validator || *c == v.select_validator {
                validators.insert(&t.s);
            }
        }
    }

    for i in queries {
        let t = &triples[i];
        let Some(lit) = qs.lit(i) else {
            continue;
        };
        let value = lit.value;
        // A prefix whose namespace SPARQL refuses is left unbound.
        let prefixes: Vec<(String, String)> =
            qs.prefixes(&t.s, t.o_span.start).into_iter().collect();
        let (parser, _) = parser_with(
            None,
            prefixes.iter().map(|(n, ns)| (n.as_str(), ns.as_str())),
        );
        let tokens = lexer::tokenize(value);
        if let Some((_, why)) = lexer::too_complex(value, &tokens) {
            push(out, lit.span, SYNTAX, why);
            continue;
        }
        let fixed = text_for_spargebra(value, &tokens);
        let query = match parser.clone().parse_query(&fixed) {
            Ok(q) => q,
            Err(_) => {
                syntax_error(&lit, parser, out);
                continue;
            }
        };
        let role = if targets.contains(&t.s) {
            Role::Target
        } else {
            let mut vars: Vec<String> = ["this", "shapesGraph", "currentShape"]
                .map(String::from)
                .into();
            let is_validator = validators.contains(&t.s) || components.contains_key(&t.s);
            if is_validator && t.p == v.ask {
                vars.push("value".into());
            }
            for c in components.get(&t.s).into_iter().flatten() {
                let ix = qs.index();
                for p in ix.objects(c, v.parameter) {
                    for path in ix.objects(p, v.path) {
                        if let Node::Iri(path) = path {
                            vars.push(
                                path[crate::knowledge::namespace_of(path).len()..].to_owned(),
                            );
                        }
                    }
                }
            }
            Role::PreBound(vars)
        };
        unsupported(&lit, &tokens, &query, &role, out);
    }
}

/// A query that cannot be parsed never runs, so that is an error; forbidden
/// constructs are warnings.
fn push(out: &mut Vec<Finding>, span: Span, code: &'static str, message: String) {
    out.push(Finding {
        span,
        error: code != UNSUPPORTED,
        code,
        message,
    });
}

/// Reports a query that does not parse, where
/// [`validate::locate`](crate::sparql::validate::locate) puts the error.
fn syntax_error(lit: &Lit, parser: SparqlParser, out: &mut Vec<Finding>) {
    let e = validate::locate(lit.value, parser, false);
    let span = match e.at {
        ErrorAt::Unknown => {
            push(out, lit.span, SYNTAX, "SPARQL syntax error".into());
            return;
        }
        // The query ends too early; mark the closing quotes.
        ErrorAt::End => lit
            .offset(lit.value.len())
            .map_or(lit.span, |s| Span::new(s, s + lit.quote)),
        ErrorAt::Token(s) => lit.span(s.start as usize, s.end as usize),
    };
    if let ErrorKind::UndeclaredPrefix { name } = &e.kind {
        push(
            out,
            span,
            PREFIX,
            format!(
                "Prefix {name}: is not declared for this query; declare it with sh:prefixes and sh:declare"
            ),
        );
        return;
    }
    let what = match e.shown_expected() {
        // spargebra ran out of fuel, worded as sparql::diagnostics words it.
        Some("query too complex") => ": too large to check (the query is too complex)".into(),
        x => x.map_or(String::new(), |x| format!(": expected {x}")),
    };
    push(out, span, SYNTAX, format!("SPARQL syntax error{what}"));
}

/// The constructs the restrictions forbid, each on its keyword token (on
/// the literal when none is found).
fn unsupported(lit: &Lit, tokens: &[Token], q: &Query, role: &Role, out: &mut Vec<Finding>) {
    let f = restrictions(q, role);
    let v = lit.value;
    let code: Vec<&Token> = tokens
        .iter()
        .filter(|t| t.kind != TokenKind::Comment)
        .collect();
    let is = |t: &Token, w: &str| t.kind == TokenKind::Keyword && t.text(v).eq_ignore_ascii_case(w);
    let on = |from: &Token, to: &Token| lit.span(from.span.start as usize, to.span.end as usize);
    let at_word = |w: &str| {
        code.iter()
            .find(|t| is(t, w))
            .map_or(lit.span, |t| on(t, t))
    };
    for (on, word) in [
        (f.minus, "MINUS"),
        (f.values, "VALUES"),
        (f.service, "SERVICE"),
    ] {
        if on {
            push(
                out,
                at_word(word),
                UNSUPPORTED,
                format!("SHACL-SPARQL does not allow {word} in a query with pre-bound variables"),
            );
        }
    }
    if f.lateral {
        push(
            out,
            at_word("LATERAL"),
            UNSUPPORTED,
            "LATERAL is not standard SPARQL".to_owned(),
        );
    }
    for var in &f.assigned {
        let span = code
            .windows(2)
            .find(|w| is(w[0], "AS") && w[1].kind == TokenKind::Var && &w[1].text(v)[1..] == var)
            .map_or(lit.span, |w| on(w[0], w[1]));
        push(
            out,
            span,
            UNSUPPORTED,
            format!("SHACL-SPARQL does not allow assigning the pre-bound variable ?{var} with AS"),
        );
    }
    if f.dropped.is_empty() {
        return;
    }
    let Role::PreBound(vars) = role else {
        return;
    };
    // Each subquery's SELECT: every one but a SELECT query's own.
    let own = usize::from(matches!(q, Query::Select { .. }));
    let selects = code.iter().enumerate().filter(|(_, t)| is(t, "SELECT"));
    for (i, select) in selects.skip(own) {
        // `SELECT *` returns the pre-bound variables once they are bound.
        let Some(returned) = projection(v, &code[i + 1..]) else {
            continue;
        };
        let required = vars
            .iter()
            .filter(|x| *x != "shapesGraph" && *x != "currentShape");
        if let Some(var) = required
            .into_iter()
            .find(|x| !returned.contains(&x.as_str()))
        {
            push(
                out,
                on(select, select),
                UNSUPPORTED,
                format!("A subquery must return the pre-bound variable ?{var}"),
            );
        }
    }
}

/// The names of the variables a SELECT returns, read from the tokens after
/// its keyword (comments left out); None for `SELECT *`.
fn projection<'v>(v: &'v str, after: &[&Token]) -> Option<Vec<&'v str>> {
    let mut names = Vec::new();
    let (mut depth, mut named) = (0usize, false);
    for t in after {
        let text = t.text(v);
        match t.kind {
            TokenKind::Keyword if text.eq_ignore_ascii_case("AS") => named = true,
            TokenKind::Keyword if depth == 0 && text.eq_ignore_ascii_case("WHERE") => break,
            TokenKind::Punct if text == "{" && depth == 0 => break,
            TokenKind::Punct if text == "*" && depth == 0 => return None,
            TokenKind::Punct if text == "(" => depth += 1,
            TokenKind::Punct if text == ")" => depth = depth.saturating_sub(1),
            TokenKind::Var if depth == 0 || named => {
                names.push(&text[1..]);
                named = false;
            }
            _ => {}
        }
    }
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::super::lint as shacl_lint;
    use super::*;
    use crate::knowledge::Source;
    use crate::syntax::PrefixMap;
    use std::sync::Arc;

    const HEAD: &str = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                        @prefix ex: <http://example.com/> .\n\
                        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
                        ex: sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\"^^xsd:anyURI ] .\n";

    fn analysis(uri: &str, text: &str) -> Arc<Analysis> {
        Arc::new(Analysis::new(
            uri.into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ))
    }

    /// The SPARQL findings for `body` after HEAD, as (code, covered text).
    fn findings(body: &str) -> Vec<(&'static str, String)> {
        findings_with(body, &[])
    }

    fn findings_with(body: &str, others: &[&str]) -> Vec<(&'static str, String)> {
        let text = format!("{HEAD}{body}");
        let a = analysis("file:///w/shapes.ttl", &text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        for (n, o) in others.iter().enumerate() {
            let uri = format!("file:///w/other{n}.ttl");
            k.set(&uri, Source::Disk, analysis(&uri, o));
        }
        shacl_lint(&a, &k)
            .into_iter()
            .filter(|f| f.code.starts_with("shacl-sparql"))
            .map(|f| {
                assert_eq!(f.error, f.code != UNSUPPORTED, "{}", f.code);
                (
                    f.code,
                    text[f.span.start as usize..f.span.end as usize].to_owned(),
                )
            })
            .collect()
    }

    fn constraint(query: &str) -> String {
        format!(
            "ex:S a sh:NodeShape ; sh:targetNode ex:x ;\n  sh:sparql [ sh:prefixes ex: ;\n    sh:select {query} ] .\n"
        )
    }

    #[test]
    fn a_valid_query_is_quiet() {
        let q = "\"\"\"\n    SELECT $this ?value WHERE { $this ex:p ?value . FILTER NOT EXISTS { ?value a ex:C } }\n  \"\"\"";
        assert_eq!(findings(&constraint(q)), vec![]);
    }

    #[test]
    fn syntax_error_at_the_parser_position() {
        let q = "\"\"\"\n    SELECT $this WHERE {\n      $this ex:p ?v ) }\"\"\"";
        assert_eq!(findings(&constraint(q)), vec![(SYNTAX, ")".to_owned())]);
        // A one-line literal with escapes before the error.
        let q = "\"SELECT $this WHERE { $this ex:p \\\"a\\\" ; ex:q ?v ) }\"";
        assert_eq!(findings(&constraint(q)), vec![(SYNTAX, ")".to_owned())]);
    }

    #[test]
    fn misspelled_keyword_is_marked() {
        let q = "\"\"\"SELECT $this WHERE {\n  $this ex:p ?v .\n  FILTRE (?v > 1) }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(SYNTAX, "FILTRE".to_owned())]
        );
    }

    /// The W3C SHACL-SPARQL tests: the unsupported-sparql ones are each
    /// warned, every other query is clean.
    #[test]
    fn w3c_sparql_tests() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/w3c/shacl/sparql");
        let mut files = vec![];
        let mut dirs = vec![std::path::PathBuf::from(root)];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "ttl") {
                    files.push(p);
                }
            }
        }
        assert!(files.len() > 20);
        for p in files {
            let text = std::fs::read_to_string(&p).unwrap();
            let uri = format!("file://{}", p.display());
            let a = analysis(&uri, &text);
            let mut k = Knowledge::default();
            k.set(&uri, Source::Disk, a.clone());
            let found: Vec<_> = shacl_lint(&a, &k)
                .into_iter()
                .filter(|f| f.code.starts_with("shacl-sparql"))
                .map(|f| (f.code, f.message))
                .collect();
            let name = p.file_name().unwrap().to_str().unwrap();
            if name.starts_with("unsupported-sparql-") {
                assert!(
                    found.len() == 1 && found[0].0 == UNSUPPORTED,
                    "{name}: {found:?}"
                );
            } else {
                assert!(found.is_empty(), "{name}: {found:?}");
            }
        }
    }

    #[test]
    fn syntax_error_at_the_end_points_at_the_closing_quotes() {
        let q = "\"\"\"SELECT $this WHERE { $this ex:p ?v \"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(SYNTAX, "\"\"\"".to_owned())]
        );
    }

    #[test]
    fn undeclared_prefix_is_named() {
        let q = "\"\"\"SELECT $this WHERE { $this foaf:name ?v }\"\"\"";
        let f = findings(&constraint(q));
        assert_eq!(f, vec![(PREFIX, "foaf:name".to_owned())]);
        let text = format!("{HEAD}{}", constraint(q));
        let a = analysis("file:///w/s.ttl", &text);
        let msg = &shacl_lint(&a, &Knowledge::default())[0].message;
        assert!(msg.contains("foaf:"), "{msg}");
    }

    #[test]
    fn an_undeclared_prefixes_node_falls_back_to_the_prefixes_in_scope() {
        // Nothing in the workspace declares ex:elsewhere: `ex:` comes from the
        // file's @prefix, `foaf:` from nowhere.
        let body = |q: &str| {
            format!("ex:S sh:sparql [ sh:prefixes ex:elsewhere ;\n  sh:select \"{q}\" ] .\n")
        };
        assert_eq!(
            findings_with(&body("SELECT $this WHERE { $this ex:p ?v }"), &[]),
            vec![]
        );
        assert_eq!(
            findings_with(&body("SELECT $this WHERE { $this foaf:name ?v }"), &[]),
            vec![(PREFIX, "foaf:name".to_owned())]
        );
    }

    #[test]
    fn prefixes_declared_in_another_document() {
        let other = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                     <http://example.com/onto> sh:declare [ sh:prefix \"foaf\" ; sh:namespace \"http://xmlns.com/foaf/0.1/\" ] .\n";
        let body = "ex:S sh:sparql [ sh:prefixes <http://example.com/onto> ;\n  sh:select \"SELECT $this WHERE { $this foaf:name ?v }\" ] .\n";
        assert_eq!(findings_with(body, &[other]), vec![]);
        assert_eq!(findings_with(body, &[]).len(), 1);
    }

    #[test]
    fn minus_values_service_are_warned() {
        let q = "\"\"\"SELECT $this WHERE { $this ?x ?any . MINUS { $this ?x \"Value\" } }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(UNSUPPORTED, "MINUS".to_owned())]
        );
        let q = "\"\"\"SELECT $this WHERE { VALUES ?any { true } }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(UNSUPPORTED, "VALUES".to_owned())]
        );
        let q = "\"\"\"SELECT $this WHERE { $this ?x ?any . SERVICE <http://a.example/> { ?a ?b ?c } }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(UNSUPPORTED, "SERVICE".to_owned())]
        );
    }

    #[test]
    fn lateral_is_warned() {
        let q = "\"\"\"SELECT $this WHERE { $this ?x ?any . LATERAL { SELECT $this ?any WHERE { $this ?b ?any } LIMIT 1 } }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(UNSUPPORTED, "LATERAL".to_owned())]
        );
    }

    #[test]
    fn prebound_assignment_and_subquery_are_warned() {
        let q = "\"\"\"SELECT $this WHERE { BIND (true AS $this) . }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(UNSUPPORTED, "AS $this".to_owned())]
        );
        let q = "\"\"\"SELECT $this WHERE { $this ?x ?any . { SELECT ?other ?b WHERE { ?other ?b ?c } } }\"\"\"";
        assert_eq!(
            findings(&constraint(q)),
            vec![(UNSUPPORTED, "SELECT".to_owned())]
        );
        let q = "\"\"\"SELECT $this WHERE { { SELECT $this WHERE { $this ?b ?c } } }\"\"\"";
        assert_eq!(findings(&constraint(q)), vec![]);
    }

    /// The class of A1/S7/S7-4 and A1/S7/S7-6: words of SPARQL in a
    /// comment or a string of a query change neither the validation's
    /// results nor the lint's findings, nor where a finding is.
    #[test]
    fn text_in_comments_and_strings_changes_nothing() {
        use crate::rdf::graph::Graph;
        use crate::shacl::validate_report;
        // Each query, with `HOLE` where the words go.
        let queries = [
            "SELECT $this ?value WHERE { $this $PATH ?value . HOLE FILTER (?value > 1) }",
            "SELECT $this ?value WHERE { $this ?PATH ?value . HOLE }",
            "SELECT $this WHERE { { SELECT ?a WHERE { ?a ?b ?c } } HOLE FILTER EXISTS { SELECT $this WHERE { $this ?p ?o } } }",
            "SELECT $this WHERE { $this ex:p ?o . HOLE MINUS { $this ex:q ?o } }",
            "SELECT $this WHERE { BIND (1 AS $this) HOLE }",
            "SELECT $this ?value WHERE { $this ex:p ?value . HOLE }",
        ];
        let words = [
            "$PATH", "?PATH", "SELECT", "MINUS", "VALUES", "AS ?x", "AS $this", "SERVICE",
        ];
        let run = |query: &str, fill: &str| {
            let before = &query[..query.find("HOLE").unwrap()];
            let query = query.replace("HOLE", fill);
            let text = format!(
                "{HEAD}ex:S a sh:NodeShape ; sh:targetNode ex:x ;\n  sh:property [ sh:path ex:p ; sh:sparql [ sh:prefixes ex: ;\n    sh:select \"\"\"{query}\"\"\" ] ] .\n\
                 ex:x ex:p 1, 2 ; ex:q 3 .\n"
            );
            let a = analysis("file:///w/shapes.ttl", &text);
            let mut k = Knowledge::default();
            k.set("file:///w/shapes.ttl", Source::Open, a.clone());
            let hole = text.find(before).unwrap() + before.len();
            let found: Vec<_> = shacl_lint(&a, &k)
                .into_iter()
                .filter(|f| f.code.starts_with("shacl-sparql"))
                .map(|f| {
                    (
                        f.code,
                        f.span.start as usize,
                        f.span.end as usize,
                        f.message,
                    )
                })
                .collect();
            let g = Graph::new(&[&a.parsed.triples]);
            let r = validate_report(&g, &|| false, None, |_| true, crate::clock::elapsed).unwrap();
            let mut results: Vec<String> = r
                .results
                .iter()
                .map(|r| format!("{:?} {:?}", g.term(r.focus), r.value.map(|v| g.term(v))))
                .chain(r.failures.iter().map(|f| f.message.clone()))
                .collect();
            results.sort();
            (text, hole, found, results)
        };
        for query in queries {
            for word in words {
                for (with, without) in [
                    (format!("# {word}\n"), "# \n".to_string()),
                    (
                        format!("FILTER (STR($this) != \"{word}\")"),
                        "FILTER (STR($this) != \"\")".to_string(),
                    ),
                ] {
                    let (_, hole, plain, plain_results) = run(query, &without);
                    let (text, _, found, results) = run(query, &with);
                    let shift = with.len() - without.len();
                    let moved: Vec<_> = found
                        .into_iter()
                        .map(|(c, s, e, m)| {
                            let back = |o: usize| if o > hole { o - shift } else { o };
                            (c, back(s), back(e), m)
                        })
                        .collect();
                    assert_eq!(moved, plain, "{text}");
                    assert_eq!(results, plain_results, "{text}");
                }
            }
        }
    }

    #[test]
    fn ask_validator_cannot_assign_value() {
        let body = "ex:C a sh:ConstraintComponent ;\n  sh:parameter [ sh:path ex:lang ] ;\n  sh:validator ex:V .\n\
                    ex:V a sh:SPARQLAskValidator ; sh:ask \"ASK { BIND (true AS ?value) . FILTER (langMatches(lang(?value), $lang)) }\" .\n";
        assert_eq!(findings(body), vec![(UNSUPPORTED, "AS ?value".to_owned())]);
        let body = "ex:C a sh:ConstraintComponent ;\n  sh:parameter [ sh:path ex:lang ] ;\n  sh:validator ex:V .\n\
                    ex:V a sh:SPARQLAskValidator ; sh:ask \"ASK { BIND (\\\"en\\\" AS ?lang) }\" .\n";
        assert_eq!(findings(body), vec![(UNSUPPORTED, "AS ?lang".to_owned())]);
    }

    #[test]
    fn targets_only_get_syntax_checks() {
        let body = "ex:S a sh:NodeShape ; sh:target [ a sh:SPARQLTarget ; sh:prefixes ex: ;\n  sh:select \"SELECT ?this WHERE { ?this a ex:C MINUS { ?this ex:p 1 } }\" ] .\n";
        assert_eq!(findings(body), vec![]);
    }

    #[test]
    fn timing_many_constraints_lint_fast() {
        let mut body = String::new();
        for i in 0..200 {
            body.push_str(&format!(
                "ex:S{i} a sh:NodeShape ; sh:targetClass ex:C ;\n  sh:sparql [ sh:prefixes ex: ; sh:message \"m\" ;\n    sh:select \"\"\"\n      SELECT $this ?value WHERE {{\n        $this ex:p{i} ?value .\n        FILTER NOT EXISTS {{ ?value a ex:D }}\n      }}\"\"\" ] .\n"
            ));
        }
        let text = format!("{HEAD}{body}");
        let a = analysis("file:///w/shapes.ttl", &text);
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        shacl_lint(&a, &k);
        let t = std::time::Instant::now();
        let n = shacl_lint(&a, &k)
            .iter()
            .filter(|f| f.code.starts_with("shacl-sparql"))
            .count();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        eprintln!("200 sh:select constraints linted in {ms:.2} ms");
        assert_eq!(n, 0);
        assert!(ms < 20.0, "{ms} ms");
    }
}
