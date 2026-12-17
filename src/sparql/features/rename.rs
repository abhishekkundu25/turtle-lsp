//! Rename in SPARQL documents: a variable in its scope (each occurrence
//! keeps its sigil), a prefix in its document (the `PREFIX` lines and every
//! prefixed name), or a term across the workspace (the RDF documents as the
//! Turtle rename does, and every SPARQL document); and the SPARQL half of a
//! term rename started in an RDF document.

use super::actions::text_edits;
use super::navigation::{Target, occurrences, prefix_of, source_of, target_at, with_others};
use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::features::navigation::{self as rdf, edited_uri, shown};
use crate::features::prefixes::Scope;
use crate::knowledge::Knowledge;
use crate::rdfxml::rename::{Effect, Refusal, line};
use crate::sparql::{Form, PrefixSource, TermRef, VarOcc};
use crate::syntax::has_scheme;
use crate::syntax::names::is_pn_local;
use crate::syntax::names::{is_pn_chars_u, is_pn_prefix};
use crate::syntax::{Iri, PrefixMap, Span};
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
        Target::Term(r) if r.form == Form::A => return None,
        // The name as written when rename reads it back as the same IRI,
        // else one it does (a relative `<people/A>` is shown as `A`).
        Target::Term(r) => {
            let written = &q.text()[r.span.start as usize..r.span.end as usize];
            let scope = Scope::in_query(q, r.span.start);
            let range = q.range(enc, r.span);
            return Some(match rdf::placeholder(r.iri.as_deref()?, written, &scope) {
                None => PrepareRenameResponse::Range(range),
                Some(placeholder) => {
                    PrepareRenameResponse::RangeWithPlaceholder { range, placeholder }
                }
            });
        }
    };
    Some(PrepareRenameResponse::Range(q.range(enc, span)))
}

/// Why prepareRename refuses at `pos` of `q`: a prefix the query takes
/// from outside, which a rename there always refuses
/// ([`external_prefix`]). `prefix_file` gives the prefixes.ttl of `q`.
pub(crate) fn prepare_refusal(
    q: &SparqlAnalysis,
    enc: Encoding,
    pos: Position,
    prefix_file: impl FnOnce() -> Option<Arc<Analysis>>,
) -> Option<String> {
    let name = super::navigation::external_prefix_at(q, enc, pos)?;
    Some(external_prefix(&name, prefix_file()))
}

/// Why prefix `old` of a query, which takes it from outside, is not renamed
/// there: where it is declared (the prefixes.ttl `prefix_file`, else the
/// settings).
fn external_prefix(old: &str, prefix_file: Option<Arc<Analysis>>) -> String {
    match prefix_file.filter(|pf| pf.parsed.prefixes.iter().any(|p| p.name == old)) {
        Some(pf) => format!(
            "prefix '{old}:' is declared in {}; rename it there",
            shown(&pf.uri)
        ),
        None => format!("prefix '{old}:' comes from the turtle.prefixes setting; rename it there"),
    }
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
        Target::Prefix { name, of, .. } => {
            let source = source_of(q, &of);
            changes.insert(
                edited_uri(&q.uri)?,
                rename_prefix(q, enc, &name, source, new_name, prefix_file)?,
            );
        }
        Target::Term(r) => {
            let old = r
                .iri
                .as_deref()
                .filter(|_| r.form != Form::A)
                .ok_or("nothing to rename here")?;
            let scope = Scope::in_query(q, r.span.start);
            let new_iri = rdf::renamed_iri_in(old, new_name, &scope, Some(k))?;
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

/// What the rename of `q` at `pos` to `new_name` does to the graphs
/// ([`Effect`]): a term's IRI reads as the new one; a variable or a prefix
/// changes none.
pub(crate) fn effect(q: &SparqlAnalysis, enc: Encoding, pos: Position, new_name: &str) -> Effect {
    let term = || {
        let Target::Term(r) = target_at(q, q.offset(enc, pos)?)? else {
            return None;
        };
        let old = r.iri.as_deref()?;
        let new = rdf::renamed_iri(old, new_name, &Scope::in_query(q, r.span.start)).ok()?;
        Some(Effect::Maps(Iri::intern(old), Iri::intern(&new)))
    };
    term().unwrap_or(Effect::Same)
}

/// Whether a rename kept its promise in query `q`: `after`, read with the
/// outside prefixes `external`, must name the same terms in the same order
/// (each IRI as `effect` leaves it), and its variables must be those of `q`
/// under one renaming: two occurrences are one variable after the rename
/// when they were before, and only then. Else the line of the first term
/// or variable that differs.
pub(crate) fn kept_query(
    q: &SparqlAnalysis,
    after: &str,
    external: &PrefixMap,
    effect: Effect,
) -> Result<(), Refusal> {
    let reparsed = crate::sparql::Document::parse_unchecked(after, external, Some(&q.uri));
    let (was, now) = (q.doc.structure(), reparsed.structure());
    let reads = |iri: &Option<String>| match (iri, effect) {
        (Some(i), Effect::Maps(old, new)) if **i == *old => Some(new.to_string()),
        (i, _) => i.clone(),
    };
    let term = (was.refs.iter().zip(&now.refs))
        .find(|(b, a)| reads(&b.iri) != a.iri)
        .map(|(_, a)| a.span.start);
    // Each occurrence as the first occurrence of its variable.
    let variables = |st: &crate::sparql::Structure| -> Vec<usize> {
        let mut first = rustc_hash::FxHashMap::default();
        (st.vars.iter().enumerate())
            .map(|(i, v)| *first.entry((v.scope, v.name.as_str())).or_insert(i))
            .collect()
    };
    let variable = (variables(was).iter().zip(variables(now)))
        .position(|(b, a)| *b != a)
        .map(|i| now.vars[i].span.start);
    let lost = was.refs.len() != now.refs.len() || was.vars.len() != now.vars.len();
    let at = match (term, variable) {
        (Some(t), Some(v)) => t.min(v),
        (Some(at), None) | (None, Some(at)) => at,
        (None, None) if lost => after.len() as u32,
        (None, None) => return Ok(()),
    };
    Err(Refusal {
        line: line(after, at),
        column: None,
        reason: "the rename would change what the query says here".into(),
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
    source: Option<PrefixSource>,
    new_name: &str,
    prefix_file: Option<Arc<Analysis>>,
) -> Result<Vec<TextEdit>, String> {
    let st = q.doc.structure();
    let new = new_name.trim_end_matches(':');
    if !is_pn_prefix(new) {
        return Err(format!("'{new_name}' is not a valid prefix name"));
    }
    if source == Some(PrefixSource::External) {
        return Err(external_prefix(old, prefix_file));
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
    // The binding at the cursor: one `PREFIX` line and the names it binds,
    // or the names declared nowhere (in an update, an operation that
    // declares the name is left alone).
    let line = match source {
        Some(PrefixSource::Declared(i)) => st.prefixes.get(i as usize),
        _ => None,
    };
    // Whole tokens: the `old:` of the declaration, each `old:local`.
    let mut reps: Vec<(Span, String)> = (line.into_iter())
        .map(|p| renamed_pname(q, p.name_span, old, new))
        .collect();
    let bound = |r: &&TermRef| r.prefix == source && prefix_of(q, r) == Some(old);
    reps.extend((st.refs.iter().filter(bound)).map(|r| renamed_pname(q, r.span, old, new)));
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
    if old == new {
        return Ok(());
    }
    let mut renamed: Vec<(&SparqlAnalysis, Vec<(Span, String)>)> = Vec::new();
    for d in docs {
        let st = d.doc.structure();
        // A use of the new name from outside would read the renamed
        // prefix, in a query that uses the old one or not.
        let taken = st.refs.iter().any(|r| {
            prefix_of(d, r) == Some(new) && !matches!(r.prefix, Some(PrefixSource::Declared(_)))
        });
        if taken {
            return Err(format!(
                "prefix '{new}:' is already used in {}",
                shown(&d.uri)
            ));
        }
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

/// Where query `q` says IRI `old` with no text for it, for RDF's and XSD's
/// vocabulary ([`rdf::said_without_text`]): `a` for `rdf:type`, a
/// collection or a reified triple for the vocabulary they imply (any `(`,
/// `<<` or `{|`, over-counting), or a literal whose datatype `old` is (a
/// plain string, a language-tagged one, a number, a boolean, with no
/// `^^`).
fn said_without_text(q: &SparqlAnalysis, old: &str) -> Option<u32> {
    use crate::sparql::lexer::{TokenKind, tokenize};
    if !rdf::said_without_text(old) {
        return None;
    }
    let refs = q.doc.structure().refs.iter();
    let keyword = refs.filter(|r| r.form == Form::A && r.iri.as_deref() == Some(old));
    if let Some(r) = keyword.map(|r| r.span.start).min() {
        return Some(r);
    }
    let text = q.text();
    // A comment is no part of a literal: the token after a string is the
    // next one that is no comment.
    let tokens = tokenize(text)
        .into_iter()
        .filter(|t| t.kind != TokenKind::Comment);
    let tokens: Vec<_> = tokens.collect();
    // A collection says rdf:first, rest and nil, a reified triple
    // rdf:reifies: any `(`, `<<` or `{|` of the query may be one.
    let rdf_ns = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    let generated = match old.strip_prefix(rdf_ns) {
        Some("first" | "rest" | "nil") => &["(", "()"][..],
        Some("reifies") => &["<<", "{|"][..],
        _ => &[][..],
    };
    let opens = |t: &&crate::sparql::lexer::Token| {
        generated.contains(&&text[t.span.start as usize..t.span.end as usize])
    };
    if let Some(t) = tokens.iter().find(opens) {
        return Some(t.span.start);
    }
    let xsd = |l: &str| format!("http://www.w3.org/2001/XMLSchema#{l}");
    let rdf = |l: &str| format!("http://www.w3.org/1999/02/22-rdf-syntax-ns#{l}");
    let implied = |i: usize| -> Option<String> {
        let t = &tokens[i];
        let written = &text[t.span.start as usize..t.span.end as usize];
        let next = tokens
            .get(i + 1)
            .map(|n| &text[n.span.start as usize..n.span.end as usize]);
        Some(match t.kind {
            TokenKind::Number if written.contains(['e', 'E']) => xsd("double"),
            TokenKind::Number if written.contains('.') => xsd("decimal"),
            TokenKind::Number => xsd("integer"),
            TokenKind::Boolean => xsd("boolean"),
            TokenKind::String if next == Some("^^") => return None,
            TokenKind::String => match next.filter(|n| n.starts_with('@')) {
                Some(tag) if tag.contains("--") => rdf("dirLangString"),
                Some(_) => rdf("langString"),
                None => xsd("string"),
            },
            _ => return None,
        })
    };
    (0..tokens.len())
        .find(|&i| implied(i).as_deref() == Some(old))
        .map(|i| tokens[i].span.start)
}

/// `new_iri` written in the form of `written`, the use `r` of query `q`
/// with `scope` the prefixes in force there, as a rename writes an RDF
/// document ([`rdf::rename_term`]): a prefixed name with its own prefix
/// when that still covers the new IRI, else with the prefixes in scope
/// (the indexed shortener), else in full; an IRI in full; a relative IRI relative
/// to the base in force there, or `Err` when the new IRI is not under it.
fn written_as(
    q: &SparqlAnalysis,
    r: &TermRef,
    scope: &Scope,
    written: &str,
    new_iri: &str,
) -> Result<String, String> {
    if let Form::PName { prefix_len } = r.form {
        let own = &written[..prefix_len as usize];
        let local = |ns: &String| new_iri.strip_prefix(ns.as_str()).filter(|l| is_pn_local(l));
        if let Some(local) = scope.get(own).filter(|ns| !ns.is_empty()).and_then(local) {
            return Ok(format!("{own}:{local}"));
        }
        return Ok(scope
            .shorten(new_iri)
            .unwrap_or_else(|| format!("<{new_iri}>")));
    }
    let raw = written.trim_start_matches('<').trim_end_matches('>');
    if has_scheme(raw) {
        return Ok(format!("<{new_iri}>"));
    }
    let st = q.doc.structure();
    let document = oxiri::Iri::parse(q.uri.clone()).ok();
    // Each BASE before the use, read against the one before it (the first
    // against the file's URL), as the evaluator reads them.
    let before = st.bases.iter().take_while(|b| b.span.end <= r.span.start);
    let base = before.fold(document, |outer, b| {
        let read = oxiri::IriRef::parse(b.iri.as_str()).ok();
        let read = read.and_then(|i| match &outer {
            Some(o) => o.resolve(&i).ok(),
            None => oxiri::Iri::parse(b.iri.clone()).ok(),
        });
        read.or(outer)
    });
    match base.and_then(|b| rdf::relative(&b, raw, new_iri)) {
        Some(relative) => Ok(format!("<{relative}>")),
        None => Err(format!(
            "can't rename in {}: line {}: <{raw}> is written relative to the query's base, which <{new_iri}> is not under: write it in full first",
            shown(&q.uri),
            line(q.text(), r.span.start)
        )),
    }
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
    if old == new_iri {
        return Ok(());
    }
    for d in docs {
        if let Some(at) = said_without_text(d, old) {
            return Err(format!(
                "can't rename in {}: line {}: <{old}> is said here with no text a rename could change",
                shown(&d.uri),
                line(d.text(), at)
            ));
        }
        // One sweep of the query's prefixes for all its uses, in order.
        let mut sweep = crate::features::prefixes::Sweep::query(d);
        let st = d.doc.structure();
        let mut reps: Vec<(Span, String)> = Vec::new();
        let uses = st
            .refs
            .iter()
            .filter(|r| r.form != Form::A && r.iri.as_deref() == Some(old));
        for r in uses {
            let written = &d.text()[r.span.start as usize..r.span.end as usize];
            let scope = sweep.at(r.span.start);
            reps.push((r.span, written_as(d, r, scope, written, new_iri)?));
        }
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
        let at = Some(PrefixSource::Declared(0));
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

    /// A1-05: the uses of an undeclared prefix are renamed where it is
    /// undeclared; a later operation's declaration of the name and its uses
    /// are another prefix.
    #[test]
    fn an_undeclared_prefix_is_renamed_where_it_is_undeclared() {
        let text =
            "INSERT DATA { ex:a ex:p 1 } ;\nPREFIX ex: <urn:x:>\nINSERT DATA { ex:b ex:p 2 }\n";
        let q = SparqlAnalysis::new("file:///q.ru".into(), text, Arc::default());
        let k = Knowledge::default();
        let pos = q.position(Encoding::Utf8, (text.find("ex:a").unwrap() + 1) as u32);
        let rdfxml = rdf::RdfXml::Edit;
        let edit = rename(&q, &k, Encoding::Utf8, pos, "local", None, &[], rdfxml).unwrap();
        let declared = text.find("PREFIX").unwrap();
        let want = format!(
            "{}{}",
            text[..declared].replace("ex:", "local:"),
            &text[declared..]
        );
        assert_eq!(
            applied(&q, &edit.changes.unwrap().into_values().next().unwrap()),
            want
        );
    }

    /// Review finding 8: an update that declares `ex:` twice has two
    /// prefixes: a rename at the first edits its declaration and the uses
    /// it binds, not the second's.
    #[test]
    fn a_prefix_declared_twice_is_renamed_by_its_binding() {
        let text = "PREFIX ex: <urn:a:>\nINSERT DATA { ex:a ex:p 1 } ;\nPREFIX ex: <urn:b:>\nINSERT DATA { ex:b ex:p 2 }\n";
        let q = SparqlAnalysis::new("file:///q.ru".into(), text, Arc::default());
        let k = Knowledge::default();
        let rdfxml = rdf::RdfXml::Edit;
        let second = text.find("PREFIX ex: <urn:b:>").unwrap();
        let want = format!(
            "{}{}",
            text[..second].replace("ex:", "e1:"),
            &text[second..]
        );
        for needle in ["PREFIX ex:", "ex:a"] {
            let at = text.find(needle).unwrap() + needle.find("ex").unwrap() + 1;
            let pos = q.position(Encoding::Utf8, at as u32);
            let edit = rename(&q, &k, Encoding::Utf8, pos, "e1", None, &[], rdfxml).unwrap();
            let edits = edit.changes.unwrap().into_values().next().unwrap();
            assert_eq!(applied(&q, &edits), want, "{needle}");
        }
    }

    /// Re-check 1: a comment between a string and its language tag (or
    /// its `^^`) is no part of the literal: `"hi" # c` then `@en` is a
    /// language-tagged string.
    #[test]
    fn a_comment_does_not_hide_a_literal_s_tag() {
        let text = "SELECT * WHERE { ?s ?p \"hi\" # c\n@en . ?s ?q \"x\" #\n^^<urn:t> }\n";
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::default());
        let rdf = "http://www.w3.org/1999/02/22-rdf-syntax-ns#langString";
        let xsd = "http://www.w3.org/2001/XMLSchema#string";
        assert!(said_without_text(&q, rdf).is_some());
        assert_eq!(said_without_text(&q, xsd), None);
    }

    /// b2-T1-6: prepareRename on a prefix the query takes from outside is
    /// refused with rename's message: from prefixes.ttl, from the settings.
    #[test]
    fn prepare_refuses_an_external_prefix() {
        let text = "PREFIX own: <urn:own:>\nSELECT * { ex:a own:p ?o }\n";
        let external = PrefixMap::from_iter([("ex".to_string(), "urn:shared:".to_string())]);
        let q = SparqlAnalysis::new("file:///w/q.rq".into(), text, Arc::new(external));
        let at = |needle: &str| q.position(Encoding::Utf8, (text.find(needle).unwrap() + 1) as u32);
        let pf = Arc::new(Analysis::new(
            "file:///w/prefixes.ttl".into(),
            "@prefix ex: <urn:shared:> .\n",
            Arc::default(),
            false,
        ));
        let refused =
            |pf: Option<Arc<Analysis>>| prepare_refusal(&q, Encoding::Utf8, at("ex:a"), || pf);
        let from_file = refused(Some(pf.clone())).unwrap();
        assert!(
            from_file.contains("prefixes.ttl; rename it there"),
            "{from_file}"
        );
        let from_settings = refused(None).unwrap();
        assert!(
            from_settings.contains("turtle.prefixes setting"),
            "{from_settings}"
        );
        let own = prepare_refusal(&q, Encoding::Utf8, at("own:p"), || Some(pf));
        assert_eq!(own, None);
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
        let edits = rename_prefix(
            &q,
            Encoding::Utf8,
            "",
            Some(PrefixSource::Declared(0)),
            "ex",
            None,
        )
        .unwrap();
        assert_eq!(
            applied(&q, &edits),
            "PREFIX ex:<http://e/>\nSELECT * { ex:s ex:p ?o }\n"
        );
        // A name glued to the variable before it.
        let q = query("PREFIX : <http://e/>\nSELECT * { ?s:p ?o }\n");
        let edits = rename_prefix(
            &q,
            Encoding::Utf8,
            "",
            Some(PrefixSource::Declared(0)),
            "ex",
            None,
        )
        .unwrap();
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
    /// The check of a rename in a query: the same terms in order, each as
    /// the rename leaves it, and the same variables under one renaming.
    #[test]
    fn a_query_is_kept_only_when_it_reads_as_the_rename_means() {
        let text = "SELECT * WHERE { ?x <urn:p> ?y . ?y a <urn:C> }\n";
        let analysis = |text: &str, external: &PrefixMap| {
            SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(external.clone()))
        };
        let none = PrefixMap::default();
        let q = analysis(text, &none);
        let maps = Effect::Maps(Iri::intern("urn:p"), Iri::intern("urn:q"));
        let kept = |after: &str, effect| kept_query(&q, after, &none, effect).map_err(|r| r.line);
        assert_eq!(kept(text, Effect::Same), Ok(()));
        assert_eq!(kept(&text.replace("urn:p", "urn:q"), maps), Ok(()));
        // The other term, the old name left, a term gone: not the rename.
        assert_eq!(kept(&text.replace("urn:C", "urn:q"), maps), Err(1));
        assert_eq!(kept(text, maps), Err(1));
        assert_eq!(kept(&text.replace("<urn:p>", "?p"), maps), Err(1));
        // A variable renamed everywhere is the same variable; renamed into
        // another one, or in one place only, it is not.
        assert_eq!(kept(&text.replace("?x", "?z"), Effect::Same), Ok(()));
        assert_eq!(kept(&text.replace("?x", "?y"), Effect::Same), Err(1));
        assert_eq!(kept(&text.replacen("?y", "?z", 1), Effect::Same), Err(1));
        // An outside prefix read otherwise changes the term.
        let ex = |ns: &str| PrefixMap::from_iter([("ex".to_string(), ns.to_string())]);
        let q = analysis("SELECT * WHERE {\n ?s ex:p ?o }\n", &ex("urn:a:"));
        let line = |external: PrefixMap| {
            kept_query(&q, q.text(), &external, Effect::Same).map_err(|r| r.line)
        };
        assert_eq!(line(ex("urn:a:")), Ok(()));
        assert_eq!(line(ex("urn:b:")), Err(2));
        assert_eq!(line(none.clone()), Err(2));
    }
}
