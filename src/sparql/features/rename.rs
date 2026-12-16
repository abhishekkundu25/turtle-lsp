//! Rename in SPARQL documents: a variable in its scope (each occurrence
//! keeps its sigil), a prefix in its document (the `PREFIX` lines and every
//! prefixed name), or a term across the workspace (the RDF documents as the
//! Turtle rename does, and every SPARQL document); and the SPARQL half of a
//! term rename started in an RDF document.

use super::actions::text_edits;
use super::navigation::{Target, occurrences, prefix_of, target_at, with_others};
use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::features::navigation::{self as rdf, edited_uri, shown};
use crate::features::prefixes::Scope;
use crate::knowledge::Knowledge;
use crate::sparql::{Form, PrefixSource, VarOcc};
use crate::syntax::Span;
use crate::syntax::names::{is_pn_chars_u, is_pn_prefix};
use lsp_types::*;
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) fn prepare_rename(
    q: &SparqlAnalysis,
    enc: Encoding,
    pos: Position,
) -> Option<PrepareRenameResponse> {
    let offset = q.offset(enc, pos)?;
    let span = match target_at(q, offset)? {
        // The name: the sigil stays.
        Target::Var(v) => crate::syntax::Span::new(v.span.start + 1, v.span.end),
        Target::Prefix { span, .. } => span,
        Target::Term(r) if r.form == Form::A || r.iri.is_none() => return None,
        Target::Term(r) => r.span,
    };
    Some(PrepareRenameResponse::Range(q.range(enc, span)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rename(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    new_name: &str,
    prefix_file: Option<Arc<Analysis>>,
    others: &[Arc<SparqlAnalysis>],
    rdfxml: rdf::RdfXml,
) -> Result<WorkspaceEdit, String> {
    let offset = q.offset(enc, pos).ok_or("invalid position")?;
    let target = target_at(q, offset).ok_or("nothing to rename here")?;
    let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
    match target {
        Target::Var(v) => {
            changes.insert(edited_uri(&q.uri)?, rename_var(q, enc, v, new_name)?);
        }
        Target::Prefix { name, span, .. } => {
            changes.insert(
                edited_uri(&q.uri)?,
                rename_prefix(q, enc, &name, span.start, new_name, prefix_file)?,
            );
        }
        Target::Term(r) => {
            let old = r
                .iri
                .as_deref()
                .filter(|_| r.form != Form::A)
                .ok_or("nothing to rename here")?;
            let new_iri = rdf::renamed_iri(old, new_name, &Scope::in_query(q, r.span.start))?;
            rdf::rename_term(k, enc, old, &new_iri, rdfxml, &mut changes)?;
            sparql_term_edits(&with_others(q, others), old, &new_iri, enc, &mut changes)?;
        }
    }
    Ok(WorkspaceEdit {
        changes: Some(changes),
        ..Default::default()
    })
}

pub(crate) fn rdf_term_rename(
    old: &str,
    new_iri: &str,
    docs: &[Arc<SparqlAnalysis>],
    enc: Encoding,
    edit: &mut WorkspaceEdit,
) -> Result<(), String> {
    let docs: Vec<&SparqlAnalysis> = docs.iter().map(|d| &**d).collect();
    sparql_term_edits(
        &docs,
        old,
        new_iri,
        enc,
        edit.changes.get_or_insert_with(HashMap::new),
    )
}

/// The edits of a rename in `q`, or why they cannot be made: one would
/// change a token it does not rename.
fn kept(q: &SparqlAnalysis, edits: Option<Vec<TextEdit>>) -> Result<Vec<TextEdit>, String> {
    edits.ok_or_else(|| {
        format!(
            "cannot rename here: the new name would change how {} reads",
            shown(&q.uri)
        )
    })
}

/// A SPARQL VARNAME.
fn is_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| is_pn_chars_u(c) || c.is_ascii_digit())
        && chars.all(|c| {
            is_pn_chars_u(c)
                || c.is_ascii_digit()
                || matches!(c, '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
        })
}

fn rename_var(
    q: &SparqlAnalysis,
    enc: Encoding,
    v: &VarOcc,
    new_name: &str,
) -> Result<Vec<TextEdit>, String> {
    let new = new_name.strip_prefix(['?', '$']).unwrap_or(new_name).trim();
    if !is_var_name(new) {
        return Err(format!("'{new_name}' is not a valid variable name"));
    }
    let occs = occurrences(q, v);
    if new == v.name {
        return Ok(Vec::new());
    }
    // The scopes the renamed variable is visible in: its own, and each
    // subquery it is written in (where it would meet a variable projected
    // from there).
    let mut scopes = vec![v.scope];
    scopes.extend(occs.iter().map(|o| o.raw_scope));
    let taken = q
        .doc
        .structure()
        .vars
        .iter()
        .any(|o| o.name == new && (scopes.contains(&o.scope) || scopes.contains(&o.raw_scope)));
    if taken {
        return Err(format!("?{new} is already used in this scope"));
    }
    let text = q.text();
    let reps = occs
        .iter()
        .map(|o| {
            (
                o.span,
                format!("{}{new}", &text[o.span.start as usize..][..1]),
            )
        })
        .collect();
    kept(q, text_edits(q, enc, reps))
}

/// Renames prefix `old`, written at `at`, in `q`: its `PREFIX` lines and
/// the prefixed names they bind (an undeclared prefix: its uses). `Err` for
/// a prefix that comes from outside the query at `at`.
fn rename_prefix(
    q: &SparqlAnalysis,
    enc: Encoding,
    old: &str,
    at: u32,
    new_name: &str,
    prefix_file: Option<Arc<Analysis>>,
) -> Result<Vec<TextEdit>, String> {
    let st = q.doc.structure();
    let new = new_name.trim_end_matches(':');
    if !is_pn_prefix(new) {
        return Err(format!("'{new_name}' is not a valid prefix name"));
    }
    let external = st
        .refs
        .iter()
        .any(|r| r.span.start == at && r.prefix == Some(PrefixSource::External));
    if external {
        return Err(
            match prefix_file.filter(|pf| pf.parsed.prefixes.iter().any(|p| p.name == old)) {
                Some(pf) => format!(
                    "prefix '{old}:' is declared in {}; rename it there",
                    shown(&pf.uri)
                ),
                None => format!(
                    "prefix '{old}:' comes from the turtle.prefixes setting; rename it there"
                ),
            },
        );
    }
    if new == old {
        return Ok(Vec::new());
    }
    if st.prefixes.iter().any(|p| p.name == new) {
        return Err(format!(
            "prefix '{new}:' is already declared in {}",
            shown(&q.uri)
        ));
    }
    if st.refs.iter().any(|r| prefix_of(q, r) == Some(new)) {
        return Err(format!(
            "prefix '{new}:' is already used in {}",
            shown(&q.uri)
        ));
    }
    let declared = st.prefixes.iter().any(|p| p.name == old);
    // Whole tokens: the `old:` of each declaration, each `old:local`.
    let mut reps: Vec<(Span, String)> = st
        .prefixes
        .iter()
        .filter(|p| p.name == old)
        .map(|p| renamed_pname(q, p.name_span, old, new))
        .collect();
    reps.extend(
        st.refs
            .iter()
            .filter(|r| {
                prefix_of(q, r) == Some(old)
                    && match r.prefix {
                        Some(PrefixSource::Declared(_)) => declared,
                        Some(PrefixSource::Undeclared) => !declared,
                        Some(PrefixSource::External) | None => false,
                    }
            })
            .map(|r| renamed_pname(q, r.span, old, new)),
    );
    kept(q, text_edits(q, enc, reps))
}

/// The prefixed name (or `PREFIX` name) of `q` at `span`, with its prefix
/// `old` written `new`.
fn renamed_pname(q: &SparqlAnalysis, span: Span, old: &str, new: &str) -> (Span, String) {
    let local = &q.text()[(span.start as usize + old.len() + 1)..span.end as usize];
    (span, format!("{new}:{local}"))
}

/// Adds the edits renaming prefix `old` to `new` in the queries `docs`,
/// which take their prefixes from the prefixes.ttl whose declaration of
/// `old` is renamed: each prefixed name whose prefix comes from outside the
/// query. An error, before any edit, when a query would read the new name
/// otherwise: it declares `new:` before such a name, or uses a `new:` it
/// does not declare (see also [`kept`]).
pub(crate) fn shared_prefix_edits(
    docs: &[&SparqlAnalysis],
    old: &str,
    new: &str,
    enc: Encoding,
    changes: &mut HashMap<Uri, Vec<TextEdit>>,
) -> Result<(), String> {
    let mut renamed: Vec<(&SparqlAnalysis, Vec<(Span, String)>)> = Vec::new();
    for d in docs {
        let st = d.doc.structure();
        let reps: Vec<(Span, String)> = st
            .refs
            .iter()
            .filter(|r| r.prefix == Some(PrefixSource::External) && prefix_of(d, r) == Some(old))
            .map(|r| renamed_pname(d, r.span, old, new))
            .collect();
        let Some(last) = reps.last().map(|(s, _)| s.start) else {
            continue;
        };
        if st
            .prefixes
            .iter()
            .any(|p| p.name == new && p.span.end <= last)
        {
            return Err(format!(
                "prefix '{new}:' is already declared in {}",
                shown(&d.uri)
            ));
        }
        let taken = st.refs.iter().any(|r| {
            prefix_of(d, r) == Some(new) && !matches!(r.prefix, Some(PrefixSource::Declared(_)))
        });
        if taken {
            return Err(format!(
                "prefix '{new}:' is already used in {}",
                shown(&d.uri)
            ));
        }
        renamed.push((d, reps));
    }
    for (d, reps) in renamed {
        let edits = kept(d, text_edits(d, enc, reps))?;
        changes
            .entry(edited_uri(&d.uri)?)
            .or_default()
            .extend(edits);
    }
    Ok(())
}

/// Adds the edits renaming IRI `old` to `new_iri` in SPARQL documents
/// `docs`: a full IRI stays one; a prefixed name takes the prefixes in
/// effect there when they shorten the new IRI, else becomes a full IRI.
/// An error when a document cannot take its edits (see [`kept`]).
fn sparql_term_edits(
    docs: &[&SparqlAnalysis],
    old: &str,
    new_iri: &str,
    enc: Encoding,
    changes: &mut HashMap<Uri, Vec<TextEdit>>,
) -> Result<(), String> {
    for d in docs {
        let mut sweep = crate::features::prefixes::Sweep::query(d);
        let reps: Vec<(Span, String)> = d
            .doc
            .structure()
            .refs
            .iter()
            .filter(|r| r.form != Form::A && r.iri.as_deref() == Some(old))
            .map(|r| {
                let short = match r.form {
                    Form::PName { .. } => sweep.at(r.span.start).shorten(new_iri),
                    _ => None,
                };
                (r.span, short.unwrap_or_else(|| format!("<{new_iri}>")))
            })
            .collect();
        if !reps.is_empty() {
            let edits = kept(d, text_edits(d, enc, reps))?;
            changes
                .entry(edited_uri(&d.uri)?)
                .or_default()
                .extend(edits);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::PrefixMap;

    #[test]
    fn a_renamed_term_is_never_written_as_an_unreadable_prefixed_name() {
        let text = "PREFIX ex: <http://example.org/>\nSELECT * { ex:a ex:p ?o . ex:b ex:p ?o }\n";
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
        let renamed = |new_iri: &str| {
            let mut changes = HashMap::new();
            sparql_term_edits(
                &[&q],
                "http://example.org/a",
                new_iri,
                Encoding::Utf16,
                &mut changes,
            )
            .unwrap();
            let edits: Vec<TextEdit> = changes.into_values().flatten().collect();
            applied(&q, &edits)
        };
        assert_eq!(
            renamed("http://example.org/-a"),
            text.replacen("ex:a", "<http://example.org/-a>", 1)
        );
        assert_eq!(
            renamed("http://example.org/a-b"),
            text.replacen("ex:a", "ex:a-b", 1)
        );
    }

    /// B2/T1/b2-T1-7: N prefix lines, then N uses of one term, renamed:
    /// time in proportion to N, not N times the prefixes. N = 1,000 and
    /// 2,000; short runs, the best of five each; at most 2.2 times plus a
    /// millisecond.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_a_term_rename_under_many_prefixes_is_linear() {
        let time = |n: usize| {
            let mut text: String = (0..n)
                .map(|i| format!("PREFIX p{i}: <http://example.org/p{i}/>\n"))
                .collect();
            text.push_str("SELECT * {\n");
            text.push_str(&"?s p0:p ?o .\n".repeat(n));
            text.push_str("}\n");
            let q = Arc::new(SparqlAnalysis::new(
                "file:///q.rq".into(),
                &text,
                Arc::new(PrefixMap::default()),
            ));
            let run = || {
                let mut edit = WorkspaceEdit::default();
                let t = std::time::Instant::now();
                rdf_term_rename(
                    "http://example.org/p0/p",
                    "http://example.org/p0/q",
                    std::slice::from_ref(&q),
                    Encoding::Utf16,
                    &mut edit,
                )
                .unwrap();
                let took = t.elapsed();
                let edits = edit.changes.unwrap().into_values().flatten().count();
                (took, edits)
            };
            let (took, edits) = (0..5).map(|_| run()).min().unwrap();
            assert_eq!(edits, n);
            took.as_secs_f64() * 1e3
        };
        let (small, large) = (time(1_000), time(2_000));
        assert!(
            large <= 2.2 * small + 1.0,
            "1,000 uses {small:.2} ms, 2,000 {large:.2} ms"
        );
    }

    #[test]
    fn a_prefix_is_renamed_only_to_a_valid_prefix_name() {
        let text = "PREFIX ex: <http://example.org/>\nSELECT * { ex:a ex:p ?o }\n";
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
        let at = text.find("ex:").unwrap() as u32;
        for bad in ["1x", "a.", "a b", "-a"] {
            assert!(
                rename_prefix(&q, Encoding::Utf16, "ex", at, bad, None).is_err(),
                "{bad}"
            );
        }
        assert!(rename_prefix(&q, Encoding::Utf16, "ex", at, "eg:", None).is_ok());
    }

    /// In an update, a use before the operation that declares the prefix
    /// takes it from outside the query: renaming the declaration leaves
    /// that use alone, and a rename started on that use is refused.
    #[test]
    fn a_prefix_rename_edits_only_the_uses_its_declaration_binds() {
        let text = "INSERT DATA { ex:a ex:p ex:o } ;\nPREFIX ex: <urn:local:>\nINSERT DATA { ex:b ex:p ex:o }\n";
        let external = PrefixMap::from_iter([("ex".to_string(), "urn:shared:".to_string())]);
        let q = SparqlAnalysis::new("file:///q.ru".into(), text, Arc::new(external));
        let k = Knowledge::default();
        let renamed = |needle: &str, plus: usize| {
            let pos = q.position(Encoding::Utf8, (text.find(needle).unwrap() + plus) as u32);
            let rdfxml = rdf::RdfXml::Edit;
            rename(&q, &k, Encoding::Utf8, pos, "local", None, &[], rdfxml)
                .map(|e| applied(&q, &e.changes.unwrap().into_values().next().unwrap()))
        };
        let declared = text.find("PREFIX").unwrap();
        let want = format!(
            "{}{}",
            &text[..declared],
            text[declared..].replace("ex:", "local:")
        );
        assert_eq!(renamed("PREFIX ex:", 8).unwrap(), want);
        assert_eq!(renamed("ex:b", 1).unwrap(), want);
        let err = renamed("ex:a", 1).unwrap_err();
        assert!(err.contains("turtle.prefixes setting"), "{err}");
    }

    /// A shared rename edits the names a query takes from outside, and is
    /// refused where the new name would read otherwise: a `PREFIX` of it
    /// before such a name, or a use of it the query does not declare.
    #[test]
    fn a_shared_prefix_rename_edits_the_outside_names_of_a_query() {
        let external = Arc::new(PrefixMap::from_iter([
            ("ex".to_string(), "urn:shared:".to_string()),
            ("set".to_string(), "urn:set:".to_string()),
        ]));
        let renamed = |text: &str, new: &str| {
            let q = SparqlAnalysis::new("file:///q.ru".into(), text, external.clone());
            let mut changes = HashMap::new();
            shared_prefix_edits(&[&q], "ex", new, Encoding::Utf8, &mut changes)
                .map(|()| applied(&q, &changes.into_values().flatten().collect::<Vec<_>>()))
        };
        let update = "INSERT DATA { ex:a ex:p ex:o } ;\nPREFIX ex: <urn:local:>\nINSERT DATA { ex:b ex:p ex:o }\n";
        assert_eq!(
            renamed(update, "eg").unwrap(),
            update.replacen("ex:a ex:p ex:o", "eg:a eg:p eg:o", 1)
        );
        let declared = "PREFIX eg: <urn:eg:>\nSELECT * { ?s ex:p eg:o }\n";
        let err = renamed(declared, "eg").unwrap_err();
        assert!(err.contains("'eg:' is already declared"), "{err}");
        // Declared after every renamed name: it binds only its own uses.
        let after =
            "INSERT DATA { ex:a ex:p 1 } ;\nPREFIX eg: <urn:eg:>\nINSERT DATA { eg:b eg:p 1 }\n";
        assert_eq!(
            renamed(after, "eg").unwrap(),
            after.replacen("ex:a ex:p", "eg:a eg:p", 1)
        );
        // From the setting, or undeclared: the new declaration would bind it.
        for new in ["set", "zz"] {
            let text = format!("SELECT * {{ ?s ex:p {new}:o }}\n");
            let err = renamed(&text, new).unwrap_err();
            assert!(err.contains("is already used"), "{text}: {err}");
        }
    }

    /// `text` with `edits` applied.
    fn applied(q: &SparqlAnalysis, edits: &[TextEdit]) -> String {
        let mut spans: Vec<(u32, u32, &str)> = edits
            .iter()
            .map(|e| {
                let at = |p| q.offset(Encoding::Utf8, p).unwrap();
                (at(e.range.start), at(e.range.end), e.new_text.as_str())
            })
            .collect();
        spans.sort_by_key(|s| std::cmp::Reverse(s.0));
        let mut out = q.text().to_string();
        for (s, e, t) in spans {
            out.replace_range(s as usize..e as usize, t);
        }
        out
    }

    /// Of two touching tokens, the one that starts at the cursor is
    /// renamed; the one that ends there only when no other starts there.
    #[test]
    fn a_rename_between_touching_tokens_takes_the_one_that_starts_there() {
        let text = "SELECT ?x?y WHERE { ?x <urn:p> ?y }";
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
        let k = Knowledge::default();
        let renamed = |at: usize, new: &str| {
            let pos = q.position(Encoding::Utf8, at as u32);
            let rdfxml = rdf::RdfXml::Edit;
            rename(&q, &k, Encoding::Utf8, pos, new, None, &[], rdfxml)
                .map(|e| applied(&q, &e.changes.unwrap().into_values().next().unwrap()))
        };
        let y = text.find("?y").unwrap();
        for at in [y, y + 1] {
            assert_eq!(
                renamed(at, "z").unwrap(),
                "SELECT ?x?z WHERE { ?x <urn:p> ?z }",
                "{at}"
            );
        }
        // At the end of the query's last `?y`: nothing starts there.
        assert_eq!(
            renamed(text.rfind("?y").unwrap() + 2, "z").unwrap(),
            "SELECT ?x?z WHERE { ?x <urn:p> ?z }"
        );
        let text = "SELECT * WHERE { ?x<urn:p>?y }";
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
        let pos = q.position(Encoding::Utf8, text.find('<').unwrap() as u32);
        let e = rename(
            &q,
            &k,
            Encoding::Utf8,
            pos,
            "urn:changed",
            None,
            &[],
            rdf::RdfXml::Edit,
        )
        .unwrap();
        assert_eq!(
            applied(&q, &e.changes.unwrap().into_values().next().unwrap()),
            "SELECT * WHERE { ?x<urn:changed>?y }"
        );
    }

    /// The renamed names stay apart from their neighbours.
    #[test]
    fn a_rename_keeps_every_other_token() {
        let query = |text: &str| {
            SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()))
        };
        let q = query("PREFIX :<http://e/>\nSELECT * { :s :p ?o }\n");
        let edits = rename_prefix(&q, Encoding::Utf8, "", 7, "ex", None).unwrap();
        assert_eq!(
            applied(&q, &edits),
            "PREFIX ex:<http://e/>\nSELECT * { ex:s ex:p ?o }\n"
        );
        // A name glued to the variable before it.
        let q = query("PREFIX : <http://e/>\nSELECT * { ?s:p ?o }\n");
        let edits = rename_prefix(&q, Encoding::Utf8, "", 7, "ex", None).unwrap();
        assert_eq!(
            applied(&q, &edits),
            "PREFIX ex: <http://e/>\nSELECT * { ?s ex:p ?o }\n"
        );
        let q = query("PREFIX ex: <http://e/>\nSELECT * { ?a ex:p ?o FILTER(?a<ex:b) }\n");
        let mut changes = HashMap::new();
        sparql_term_edits(
            &[&q],
            "http://e/b",
            "http://f/b",
            Encoding::Utf8,
            &mut changes,
        )
        .unwrap();
        let edits: Vec<TextEdit> = changes.into_values().flatten().collect();
        let out = applied(&q, &edits);
        assert_eq!(
            out,
            "PREFIX ex: <http://e/>\nSELECT * { ?a ex:p ?o FILTER(?a<<http://f/b>) }\n"
        );
        assert!(
            spargebra::SparqlParser::new().parse_query(&out).is_ok(),
            "{out}"
        );
        // Without the `<`, the new IRI would read as one: no rename.
        let q = query("PREFIX ex: <http://e/>\nSELECT * { ?a ex:p ?o FILTER(?a ex:b) }\n");
        let edits = sparql_term_edits(
            &[&q],
            "http://e/b",
            "http://f/b",
            Encoding::Utf8,
            &mut HashMap::new(),
        );
        assert!(edits.unwrap_err().starts_with("cannot rename here"));
    }
}
