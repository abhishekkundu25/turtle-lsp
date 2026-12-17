//! Code actions in SPARQL documents, with the Turtle titles and kinds: the
//! quick fixes for the diagnostics (add a `PREFIX`, add all missing ones,
//! remove an unused one, change a misspelled term) and the refactorings
//! (organise prefixes, shorten and expand IRIs). Nothing here writes
//! `@prefix` or touches `owl:imports`.

use super::edits::add_prefix;
use super::navigation::{PrefixOf, Target, prefix_of, target_at};
use crate::analysis::{Encoding, SparqlAnalysis};
use crate::features::diagnostics::{Options, SOURCE};
use crate::features::prefixes::Scope;
use crate::features::quickfix::{FixData, candidate_title, prefix_candidates, removal};
use crate::features::refactor::{
    Directive, expand_iri, line_content_end, organise_block, wanted, workspace_edit,
};
use crate::knowledge::Knowledge;
use crate::sparql::lexer::{self, TokenKind};
use crate::sparql::{Form, Level, PrefixSource, TermRef};
use crate::syntax::Span;
use crate::syntax::names::{newline, shorten, token_edits_after};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::json;
use std::cell::{OnceCell, RefCell};

/// `data.turtle` of a "Shorten all IRIs in file" offered without its edit.
const SHORTEN_ALL: &str = "shorten-all";

#[cfg(test)]
thread_local! {
    /// The work of the quick fixes on this thread: the findings and the
    /// references of the query they read. A clock cannot tell it from a
    /// slow machine.
    static FIXER_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Adds `n` to [`FIXER_WORK`] in a test build.
fn work(_n: usize) {
    #[cfg(test)]
    FIXER_WORK.with(|w| w.set(w.get() + _n));
}

/// The quick fixes of one SPARQL document. What it works out about the
/// query (what its checks flag now, the lexing after a new `PREFIX` line) it
/// keeps, so the fixes of thousands of diagnostics cost no more than one
/// each.
pub(crate) struct Fixer<'a> {
    q: &'a SparqlAnalysis,
    k: &'a Knowledge,
    enc: Encoding,
    uri: &'a Uri,
    /// [`Fixer::flagged_now`]: what the query's own checks flag now.
    flagged: OnceCell<FxHashSet<(&'a str, Span)>>,
    /// [`Fixer::replaceable`]: the replacements the lints propose now.
    replacements: OnceCell<FxHashSet<(String, Range, String)>>,
    /// Every `PREFIX` line goes to one place: what follows is lexed once.
    tails: Tails,
    /// [`Fixer::declaration`] by prefix and namespace.
    declarations: RefCell<FxHashMap<(String, String), Option<TextEdit>>>,
}

impl<'a> Fixer<'a> {
    /// A fixer for `q`, whose edits go to `uri`.
    pub(crate) fn new(
        q: &'a SparqlAnalysis,
        k: &'a Knowledge,
        enc: Encoding,
        uri: &'a Uri,
    ) -> Fixer<'a> {
        Fixer {
            q,
            k,
            enc,
            uri,
            flagged: OnceCell::new(),
            replacements: OnceCell::new(),
            tails: Tails::default(),
            declarations: RefCell::default(),
        }
    }

    /// The span `r` names in the query as it is now: none for a range made
    /// for another text.
    fn span(&self, r: Range) -> Option<Span> {
        let (q, enc) = (self.q, self.enc);
        let (start, end) = (q.exact_offset(enc, r.start)?, q.exact_offset(enc, r.end)?);
        (start <= end).then(|| Span::new(start, end))
    }

    /// Whether the query's own checks flag `code` at `s` now: a client's
    /// prefix diagnostic is fixed only where one of these is.
    fn flagged_now(&self, code: &str, s: Span) -> bool {
        let flagged = self.flagged.get_or_init(|| {
            work(self.q.doc.diagnostics().len());
            let found = self.q.doc.diagnostics().iter();
            found.map(|f| (f.code, f.span)).collect()
        });
        flagged.contains(&(code, s))
    }

    /// Whether a lint of the query as it is now proposes `replace` for the
    /// range of `d`, under its code: a client's diagnostic made before the
    /// `PREFIX` line or the term changed names no such finding. The lints
    /// are those [`super::diagnostics::diagnostics`] runs, all turned on.
    fn replaceable(&self, d: &Diagnostic, code: &str, replace: &str) -> bool {
        let live = self.replacements.get_or_init(|| {
            let found =
                super::diagnostics::diagnostics(self.q, self.k, self.enc, &Options::default());
            work(found.len());
            let replacement = |d: Diagnostic| match (FixData::of(&d)?, d.code?) {
                (FixData::Replace { replace, .. }, NumberOrString::String(code)) => {
                    Some((code, d.range, replace))
                }
                _ => None,
            };
            found.into_iter().filter_map(replacement).collect()
        });
        live.contains(&(code.to_string(), d.range, replace.to_string()))
    }

    /// The edit that declares `prefix` as `ns` ([`add_prefix`], in the
    /// document's line ending). Every use of the prefix gets the same one,
    /// so it is worked out once, not once per use.
    fn declaration(&self, prefix: &str, ns: &str) -> Option<TextEdit> {
        let key = (prefix.to_string(), ns.to_string());
        if let Some(edit) = self.declarations.borrow().get(&key) {
            return edit.clone();
        }
        let edit = add_prefix(self.q, self.enc, prefix, ns, &self.tails)
            .map(|fix| in_document_style(self.q, fix));
        self.declarations.borrow_mut().insert(key, edit.clone());
        edit
    }

    fn quick(
        &self,
        title: String,
        d: &Diagnostic,
        edits: Vec<TextEdit>,
        preferred: bool,
    ) -> CodeAction {
        CodeAction {
            title,
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(vec![d.clone()]),
            edit: Some(workspace_edit(self.uri, edits)),
            is_preferred: Some(preferred),
            ..Default::default()
        }
    }

    /// The quick fixes for `d` alone, the preferred one first. Nothing here
    /// looks at the other diagnostics.
    pub(crate) fn for_diagnostic(&self, d: &Diagnostic) -> Vec<CodeAction> {
        let (q, enc) = (self.q, self.enc);
        if d.source.as_deref() != Some(SOURCE) {
            return Vec::new();
        }
        let Some(NumberOrString::String(code)) = &d.code else {
            return Vec::new();
        };
        match code.as_str() {
            "undeclared-prefix" => {
                let Some(FixData::UndeclaredPrefix {
                    prefix: p,
                    candidates,
                    ..
                }) = FixData::of(d)
                else {
                    return Vec::new();
                };
                // A diagnostic made before the prefix was declared would
                // declare it twice.
                let undeclared = self.span(d.range).is_some_and(|s| {
                    q.text()
                        .get(s.start as usize..s.end as usize)
                        .and_then(|t| t.split(':').next())
                        == Some(&p)
                        && self.flagged_now("undeclared-prefix", s)
                });
                if !undeclared {
                    return Vec::new();
                }
                let mut out = Vec::new();
                for (i, c) in candidates.iter().enumerate() {
                    let title = candidate_title(&p, c, "PREFIX");
                    // A declaration after the use does not declare it.
                    let before_use = |f: &TextEdit| f.range.start <= d.range.start;
                    let Some(fix) = self.declaration(&p, &c.namespace).filter(before_use) else {
                        continue;
                    };
                    out.push(self.quick(title, d, vec![fix], i == 0));
                }
                out
            }
            "unused-prefix" | "duplicate-prefix" => {
                // Only where the query's own checks flag a declaration now.
                let Some(span) = self.span(d.range).filter(|&s| self.flagged_now(code, s)) else {
                    return Vec::new();
                };
                let span = removal(q.text(), span);
                let Some(fix) = text_edits(q, enc, vec![(span, String::new())]) else {
                    return Vec::new();
                };
                let title = if code == "unused-prefix" {
                    "Remove unused prefix"
                } else {
                    "Remove duplicate prefix"
                };
                vec![self.quick(title.into(), d, fix, true)]
            }
            "unknown-term" | crate::features::lint::CODE => {
                let Some(FixData::Replace { replace: rep, .. }) = FixData::of(d) else {
                    return Vec::new();
                };
                let Some(at) = self
                    .span(d.range)
                    .filter(|_| self.replaceable(d, code, &rep))
                else {
                    return Vec::new();
                };
                let Some(fix) = text_edits(q, enc, vec![(at, rep.clone())]) else {
                    return Vec::new();
                };
                vec![self.quick(format!("Change to '{rep}'"), d, fix, true)]
            }
            _ => Vec::new(),
        }
    }

    /// "Add all missing prefixes (n)" when more than one undeclared prefix
    /// has a namespace to add: one edit declaring each with its best
    /// candidate. It reads the whole query, so it is made once per request.
    /// A prefix used before the edit's line is left out: the line would
    /// not declare it.
    pub(crate) fn add_all_missing(&self) -> Option<CodeAction> {
        let (q, k, enc) = (self.q, self.k, self.enc);
        let mut all: Vec<(&str, String, u32)> = Vec::new();
        work(q.doc.structure().refs.len());
        for r in &q.doc.structure().refs {
            let Some(p) = prefix_of(q, r).filter(|_| r.prefix == Some(PrefixSource::Undeclared))
            else {
                continue;
            };
            if !all.iter().any(|(n, ..)| *n == p)
                && let Some(c) = prefix_candidates(p, k).into_iter().next()
            {
                all.push((p, c.namespace, r.span.start));
            }
        }
        if all.len() < 2 {
            return None;
        }
        let line = |(p, ns, _): &(&str, String, u32)| format!("PREFIX {p}: <{ns}>");
        let mut fix = add_prefix(q, enc, all[0].0, &all[0].1, &self.tails)?;
        let first = line(&all[0]);
        let at = q.exact_offset(enc, fix.range.start)?;
        all.retain(|&(.., used)| at <= used);
        if all.len() < 2 {
            return None;
        }
        let lines: Vec<String> = all.iter().map(line).collect();
        fix.new_text = fix.new_text.replacen(&first, &lines.join("\n"), 1);
        let fix = in_document_style(q, fix);
        Some(CodeAction {
            title: format!("Add all missing prefixes ({})", all.len()),
            kind: Some(CodeActionKind::QUICKFIX),
            edit: Some(workspace_edit(self.uri, vec![fix])),
            ..Default::default()
        })
    }
}

pub(crate) fn code_actions(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    params: &CodeActionParams,
    lazy: bool,
) -> Vec<CodeActionOrCommand> {
    let uri = &params.text_document.uri;
    let only = params.context.only.as_deref();
    let mut out: Vec<CodeAction> = Vec::new();
    let edit = |edits: Vec<TextEdit>| Some(workspace_edit(uri, edits));

    // ---- quick fixes ----
    // A prefix several diagnostics miss is fixed once, at the first that
    // gets a fix.
    let fixer = Fixer::new(q, k, enc, uri);
    let mut missing: Vec<String> = Vec::new();
    for d in &params.context.diagnostics {
        let prefix = match FixData::of(d) {
            Some(FixData::UndeclaredPrefix { prefix, .. }) => Some(prefix),
            _ => None,
        };
        if prefix.as_ref().is_some_and(|p| missing.contains(p)) {
            continue;
        }
        let fixes = fixer.for_diagnostic(d);
        if let Some(p) = prefix.filter(|_| !fixes.is_empty()) {
            missing.push(p);
        }
        out.extend(fixes);
    }
    out.extend(fixer.add_all_missing());
    out.retain(|a| a.kind.as_ref().is_none_or(|kind| wanted(only, kind)));

    // ---- refactorings ----
    if wanted(only, &CodeActionKind::SOURCE_ORGANIZE_IMPORTS)
        && let Some(fix) = organise(q, enc)
    {
        out.push(CodeAction {
            title: "Organise prefixes".into(),
            kind: Some(CodeActionKind::SOURCE_ORGANIZE_IMPORTS),
            edit: edit(vec![fix]),
            ..Default::default()
        });
    }
    if wanted(only, &CodeActionKind::REFACTOR_REWRITE) {
        let rewrite = |title: String, edits: Option<Vec<TextEdit>>, data| CodeAction {
            title,
            kind: Some(CodeActionKind::REFACTOR_REWRITE),
            edit: edits.map(|e| workspace_edit(uri, e)),
            data,
            ..Default::default()
        };
        let start = q.offset(enc, params.range.start).unwrap_or(0);
        let end = q.offset(enc, params.range.end).unwrap_or(start).max(start);
        if let Some(r) = ref_in(q, start, end)
            && let Some(iri) = r.iri.as_deref()
        {
            let at = |new_text: String| text_edits(q, enc, vec![(r.span, new_text)]);
            match r.form {
                Form::Iri => {
                    if let Some(pname) = shorten(iri, &Scope::in_query(q, r.span.start))
                        && let Some(edits) = at(pname.clone())
                    {
                        let title = format!("Shorten IRI to {pname}");
                        out.push(rewrite(title, Some(edits), None));
                    }
                }
                Form::PName { .. } => {
                    if let Some(edits) = expand_iri(iri, true).and_then(at) {
                        out.push(rewrite("Expand to full IRI".into(), Some(edits), None));
                    }
                }
                Form::A => {}
            }
        }
        let data = json!({ "uri": uri, "turtle": SHORTEN_ALL });
        let edits = if lazy {
            shortenable(q).next().map(|_| None)
        } else {
            shorten_all_edits(q, enc)
                .filter(|e| !e.is_empty())
                .map(Some)
        };
        if let Some(edits) = edits {
            out.push(rewrite(
                "Shorten all IRIs in file".into(),
                edits,
                Some(data),
            ));
        }
    }
    out.into_iter()
        .map(CodeActionOrCommand::CodeAction)
        .collect()
}

pub(crate) fn resolve_code_action(
    q: &SparqlAnalysis,
    enc: Encoding,
    mut action: CodeAction,
) -> CodeAction {
    let Some(data) = action.data.as_ref() else {
        return action;
    };
    if data["turtle"].as_str() != Some(SHORTEN_ALL) {
        return action;
    }
    let Ok(uri) = serde_json::from_value::<Uri>(data["uri"].clone()) else {
        return action;
    };
    action.edit = shorten_all_edits(q, enc).map(|e| workspace_edit(&uri, e));
    action
}

/// `edit` with the document's line ending in its text.
fn in_document_style(q: &SparqlAnalysis, mut edit: TextEdit) -> TextEdit {
    let nl = newline(q.text());
    if nl != "\n" {
        edit.new_text = edit.new_text.replace('\n', nl);
    }
    edit
}

/// The ref under the cursor, or the first one inside a selection.
fn ref_in(q: &SparqlAnalysis, start: u32, end: u32) -> Option<&TermRef> {
    match target_at(q, start) {
        Some(
            Target::Term(r)
            | Target::Prefix {
                of: PrefixOf::Name(r),
                ..
            },
        ) => Some(r),
        _ => {
            let refs = &q.doc.structure().refs;
            let i = refs.partition_point(|r| r.span.start < start);
            refs.get(i).filter(|r| r.span.start < end)
        }
    }
}

/// Every `<...>` a prefix in effect there shortens, with its prefixed name,
/// in one pass in text order.
fn shortenable(q: &SparqlAnalysis) -> impl Iterator<Item = (Span, String)> + '_ {
    let mut sweep = crate::features::prefixes::Sweep::query(q);
    q.doc
        .structure()
        .refs
        .iter()
        .filter(|r| r.form == Form::Iri)
        .filter_map(move |r| Some((r.span, sweep.at(r.span.start).shorten(r.iri.as_deref()?)?)))
}

fn shorten_all_edits(q: &SparqlAnalysis, enc: Encoding) -> Option<Vec<TextEdit>> {
    text_edits(q, enc, shortenable(q).collect())
}

/// Edits replacing whole tokens, through [`token_edits_after`] on a window
/// around them: how `<` lexes depends on the brackets open before it, so the
/// window starts where the document kept the lexer's state, and it ends two
/// tokens past the last edit, where the edited text leaves the lexer as the
/// old one did (else at the end of the text), so what follows lexes as before.
/// `None` when the edits cannot keep the tokens (see [`token_edits_after`]).
pub(super) fn text_edits(
    q: &SparqlAnalysis,
    enc: Encoding,
    reps: Vec<(Span, String)>,
) -> Option<Vec<TextEdit>> {
    text_edits_with(q, enc, reps, &Tails::default())
}

/// What [`text_edits_with`] lexed of the text after its edits, from a place
/// the lexer may resume: (where that starts, where the window ends, the
/// state there), its tokens and the state after them. The `PREFIX` lines
/// completion offers all go in one place and leave the lexer in one state,
/// so they share the lexing of what follows.
#[derive(Default)]
pub(crate) struct Tails(RefCell<Vec<Tail>>);

type Tail = (
    (usize, usize, lexer::State),
    Vec<(TokenKind, Span)>,
    lexer::State,
);

/// [`text_edits`], lexing the text after the edits once per state in `tails`.
pub(super) fn text_edits_with(
    q: &SparqlAnalysis,
    enc: Encoding,
    reps: Vec<(Span, String)>,
    tails: &Tails,
) -> Option<Vec<TextEdit>> {
    let (text, tokens) = (q.text(), q.doc.tokens());
    let lo = reps.iter().map(|r| r.0.start).min().unwrap_or(0);
    let hi = reps.iter().map(|r| r.0.end).max().unwrap_or(0);
    let (from, state) = q.doc.lexer_state_at(lo);
    // The state each text lexed ends in: the window's first, the edited window's last.
    let ends = RefCell::new(Vec::new());
    // `s`, a window edited or not, ends with `text[hi..to]`.
    let lex_text = |s: &str, to: usize| {
        let after = s.len() - (to - hi as usize);
        let (mut tokens, mut end, at) = lexer::resume_until(s, state.clone(), after);
        if at < s.len() {
            let key = (to - (s.len() - at), to, end);
            let mut tails = tails.0.borrow_mut();
            let i = match tails.iter().position(|t| t.0 == key) {
                Some(i) => i,
                None => {
                    let (rest, last) = lexer::resume(&s[at..], key.2.clone());
                    tails.push((key, rest, last));
                    tails.len() - 1
                }
            };
            let (_, rest, last) = &tails[i];
            let moved = |s: Span| Span::new(s.start + at as u32, s.end + at as u32);
            tokens.extend(rest.iter().map(|&(k, s)| (k, moved(s))));
            end = last.clone();
        }
        ends.borrow_mut().push(end);
        tokens
    };
    let reps: Vec<_> = reps
        .into_iter()
        .map(|(s, r)| (Span::new(s.start - from, s.end - from), r))
        .collect();
    // The lexer remembers the last two tokens: past them, at a gap, the states can meet again.
    let (mut to, mut more) = (hi as usize, 2);
    for t in &tokens[tokens.partition_point(|t| t.span.end <= hi)..] {
        if more == 0 && t.span.start as usize > to {
            break;
        }
        more -= usize::from(more > 0 && t.kind != TokenKind::Comment);
        to = t.span.end as usize;
    }
    let edits_to = |to: usize| {
        let window = &text[from as usize..to];
        let edits = token_edits_after(window, reps.clone(), &lexer::kinds, &|s| lex_text(s, to));
        let ends = ends.take();
        (to == text.len() || ends.first() == ends.last()).then_some(edits?)
    };
    let edits = edits_to(to).or_else(|| edits_to(text.len()))?;
    let edits = edits
        .into_iter()
        .map(|(span, new_text)| TextEdit {
            range: q.range(enc, Span::new(span.start + from, span.end + from)),
            new_text,
        })
        .collect();
    Some(edits)
}

/// Sorts the prologue's run of `PREFIX` lines, drops duplicates and unused
/// ones; `None` when a prefix is redefined, a `BASE` or `VERSION` sits in
/// the run, it has a syntax error, or nothing would change. The comment
/// lines above the first `PREFIX` stay where they are.
fn organise(q: &SparqlAnalysis, enc: Encoding) -> Option<TextEdit> {
    let st = q.doc.structure();
    let text = q.text();
    let first_op = st.operations.first().map_or(u32::MAX, |o| o.keyword.start);
    let block: Vec<_> = st
        .prefixes
        .iter()
        .filter(|p| p.span.end <= first_op)
        .collect();
    let (first, last) = (block.first()?, block.last()?);
    let iri = |p: &crate::sparql::PrefixDecl| p.resolved.clone().unwrap_or_else(|| p.iri.clone());
    let mut iris: FxHashMap<&str, String> = FxHashMap::default();
    for p in &st.prefixes {
        if iris
            .insert(&p.name, iri(p))
            .is_some_and(|prev| prev != iri(p))
        {
            return None;
        }
    }
    let (start, end) = (first.span.start, last.span.end);
    let region_end = line_content_end(text, end as usize) as u32;
    let barrier = st
        .bases
        .iter()
        .map(|b| b.span)
        .chain(st.versions.iter().map(|v| v.span))
        .any(|s| s.start > start && s.start < end);
    let broken = q
        .doc
        .diagnostics()
        .iter()
        .any(|d| d.level == Level::Error && d.span.start < region_end && d.span.end >= start);
    if barrier || broken {
        return None;
    }
    let used: FxHashSet<&str> = st.refs.iter().filter_map(|r| prefix_of(q, r)).collect();
    let directives: Vec<Directive> = block
        .iter()
        .map(|p| Directive {
            name: &p.name,
            span: p.span,
        })
        .collect();
    let (span, new_text) = organise_block(text, &directives, |n| used.contains(n), start as usize)?;
    Some(TextEdit {
        range: q.range(enc, span),
        new_text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::PrefixMap;
    use std::sync::Arc;

    /// "Change to" in a group of `n` triples lexes the text around the term,
    /// not the operation: the bytes lexed do not grow with `n`.
    #[test]
    fn a_token_edit_lexes_its_neighbourhood_not_the_operation() {
        let lexed = |n: usize, new: &str| {
            let text = format!(
                "SELECT * WHERE {{ {}FILTER(?s < ex:a) }}",
                "?s ?p ?o . ".repeat(n)
            );
            let q =
                SparqlAnalysis::new("file:///q.rq".into(), &text, Arc::new(PrefixMap::default()));
            let at = text.find("ex:a").unwrap() as u32;
            lexer::LEXED.with(|c| c.set(0));
            let edits = text_edits(
                &q,
                Encoding::Utf8,
                vec![(Span::new(at, at + 4), new.into())],
            );
            let edits: Vec<_> = edits.into_iter().flatten().map(|e| e.new_text).collect();
            (edits, lexer::LEXED.with(|c| c.get()))
        };
        // In context the `<` is the operator, so the IRI needs no space.
        let (one, two) = (lexed(10_000, "<http://e/b>"), lexed(20_000, "<http://e/b>"));
        assert_eq!(one.0, ["<http://e/b>"]);
        assert!(
            one.1 < 4096 && two.1 < 4096,
            "{} then {} bytes",
            one.1,
            two.1
        );
        // An edit that opens a group changes how the rest lexes: the window grows to the end.
        assert_eq!(lexed(10, "{").0, ["{"]);
    }

    /// The new text of each edit `text_edits` makes for `(token, new)` in `text`.
    fn edited(text: &str, token: &str, new: &str) -> Option<Vec<String>> {
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
        let at = text.rfind(token).unwrap() as u32;
        let reps = vec![(Span::new(at, at + token.len() as u32), new.into())];
        let edits = text_edits(&q, Encoding::Utf8, reps)?;
        Some(edits.into_iter().map(|e| e.new_text).collect())
    }

    /// Each action offered with the cursor on the last `token` of `text`,
    /// with the text its edit leaves.
    fn offered(text: &str, token: &str) -> Vec<(String, String)> {
        let q = SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
        let (k, enc) = (Knowledge::default(), Encoding::Utf8);
        let at = text.rfind(token).unwrap() as u32;
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: "file:///q.rq".parse().unwrap(),
            },
            range: q.range(enc, Span::new(at, at)),
            context: CodeActionContext {
                diagnostics: super::super::diagnostics::diagnostics(
                    &q,
                    &k,
                    enc,
                    &Default::default(),
                ),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let mut out = Vec::new();
        for a in code_actions(&q, &k, enc, &params, false) {
            let CodeActionOrCommand::CodeAction(a) = a else {
                continue;
            };
            let changes = a.edit.and_then(|e| e.changes).unwrap_or_default();
            let mut edits: Vec<_> = changes.into_values().flatten().collect();
            edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
            let mut after = text.to_owned();
            for e in edits {
                let (s, t) = (q.offset(enc, e.range.start), q.offset(enc, e.range.end));
                after.replace_range(s.unwrap() as usize..t.unwrap() as usize, &e.new_text);
            }
            out.push((a.title, after));
        }
        out
    }

    /// Between two touching tokens, the actions are for the one that starts
    /// at the cursor: none for a variable.
    #[test]
    fn an_action_between_touching_tokens_is_for_the_one_that_starts_there() {
        let rewrites = |text: &str, token: &str| -> Vec<String> {
            let rewrite = |t: &String| t.starts_with("Shorten IRI to") || t.starts_with("Expand");
            offered(text, token)
                .into_iter()
                .map(|a| a.0)
                .filter(rewrite)
                .collect()
        };
        let prologue = "PREFIX foaf: <http://xmlns.com/foaf/0.1/>\n";
        let iri = format!("{prologue}SELECT * WHERE {{ ?s<http://xmlns.com/foaf/0.1/name>?o }}");
        assert_eq!(rewrites(&iri, "?o"), Vec::<String>::new());
        assert_eq!(
            rewrites(&iri, "<http://xmlns.com/foaf/0.1/name>"),
            ["Shorten IRI to foaf:name"]
        );
        let pname = format!("{prologue}SELECT * WHERE {{ ?s foaf:name?o }}");
        assert_eq!(rewrites(&pname, "?o"), Vec::<String>::new());
        assert_eq!(rewrites(&pname, "foaf:name"), ["Expand to full IRI"]);
    }

    #[test]
    fn organise_refuses_a_non_comment_line_between_prefixes() {
        let text =
            "foo\nPREFIX b: <http://b/>\nbar\nPREFIX a: <http://a/>\nSELECT * { a:x b:y ?z }\n";
        let actions = offered(text, "foo");
        assert!(
            !actions
                .iter()
                .any(|(title, _)| title == "Organise prefixes"),
            "{actions:?}"
        );
    }

    #[test]
    fn an_iri_that_would_read_as_less_than_is_not_offered() {
        let text = "PREFIX ex: <http://e/>\nSELECT * { ?a ex:p ?o FILTER(?a ex:b) }\n";
        let expand = |token: &str| {
            offered(text, token)
                .into_iter()
                .any(|(title, _)| title == "Expand to full IRI")
        };
        assert!(expand("ex:p"));
        assert!(!expand("ex:b"));
    }

    #[test]
    fn a_prefix_named_prefix_is_removed_with_its_keyword() {
        let text = "PREFIX PREFIX:<http://example/># c";
        let removed = offered(text, "PREFIX:")
            .into_iter()
            .find(|(title, _)| title == "Remove unused prefix");
        assert_eq!(removed.map(|r| r.1).as_deref(), Some("# c"));
    }

    #[test]
    fn an_iri_is_shortened_to_a_prefix_named_prefix() {
        for (body, want) in [
            (
                "SELECT * { ?s ?p <http://example.org/> }",
                "SELECT * { ?s ?p prefix: }",
            ),
            (
                "DESCRIBE <http://example.org/> <urn:o>",
                "DESCRIBE prefix: <urn:o>",
            ),
        ] {
            let text = format!("PREFIX prefix: <http://example.org/>\n{body}");
            let shortened = offered(&text, "<http://example.org/>")
                .into_iter()
                .find(|(title, _)| title.starts_with("Shorten IRI"));
            assert_eq!(
                shortened,
                Some((
                    "Shorten IRI to prefix:".to_owned(),
                    format!("PREFIX prefix: <http://example.org/>\n{want}")
                )),
                "{body}"
            );
        }
    }

    #[test]
    fn the_empty_local_name_stays_apart_from_a_keyword() {
        let iri = "<http://e/>";
        let text = format!("PREFIX : {iri}\nSELECT * {{ BIND((1+{iri}SELECT *?o) AS ?x) }}");
        assert_eq!(edited(&text, iri, ":"), Some(vec![": ".to_owned()]));
    }

    /// The quick fixes the diagnostics of the query `old` get on `new`.
    fn replayed(old: &str, new: &str) -> Vec<String> {
        let uri = "file:///q.rq";
        let before = SparqlAnalysis::new(uri.into(), old, Arc::new(PrefixMap::default()));
        let after = SparqlAnalysis::new(uri.into(), new, Arc::new(PrefixMap::default()));
        let (k, enc) = (Knowledge::default(), Encoding::Utf8);
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: uri.parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics: super::super::diagnostics::diagnostics(
                    &before,
                    &k,
                    enc,
                    &Default::default(),
                ),
                only: Some(vec![CodeActionKind::QUICKFIX]),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        code_actions(&after, &k, enc, &params, false)
            .into_iter()
            .map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => c.title,
                CodeActionOrCommand::Command(c) => c.title,
            })
            .collect()
    }

    /// The quick fixes of a query with `n` undeclared uses of one prefix,
    /// asked with all their diagnostics: the fastest of three runs.
    #[cfg(not(debug_assertions))]
    fn fixes_took(n: usize) -> std::time::Duration {
        let uri = "file:///q.rq";
        let text = format!("SELECT * {{ {}}}\n", "?s foaf:x ?o . ".repeat(n));
        let q = SparqlAnalysis::new(uri.into(), &text, Arc::new(PrefixMap::default()));
        let (k, enc) = (Knowledge::default(), Encoding::Utf8);
        let diagnostics = super::super::diagnostics::diagnostics(&q, &k, enc, &Default::default());
        assert_eq!(diagnostics.len(), n);
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: uri.parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics,
                only: Some(vec![CodeActionKind::QUICKFIX]),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        (0..3)
            .map(|_| {
                let t = std::time::Instant::now();
                code_actions(&q, &k, enc, &params, false);
                t.elapsed()
            })
            .min()
            .unwrap()
    }

    /// Many diagnostics of one prefix: the fixes cost what the diagnostics
    /// are, not their square.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_the_fixes_of_many_undeclared_uses_take_linear_time() {
        let (small, big) = (fixes_took(5_000), fixes_took(20_000));
        assert!(
            big < small * 6 + std::time::Duration::from_millis(5),
            "{big:?} for 20,000 uses, {small:?} for 5,000"
        );
    }

    /// B2/T3/b2-T3-10: the fixes of a query's findings through
    /// [`crate::batch::analyse`] (`check --format json`) do work in
    /// proportion to the findings: one fixer per query, not the set of
    /// current findings and the references "Add all missing prefixes" reads
    /// gathered again for each diagnostic. Counted ([`FIXER_WORK`]), not
    /// timed: double the undeclared uses, at most 2.05 times the work. The
    /// code before 08/04 (1.0 s at 5,000 findings, 8.1 s at 10,000) counted
    /// 8,000,000, 32,000,000 and 128,000,000 at 1,000, 2,000 and 4,000
    /// lines; now 2,000, 4,000 and 8,000.
    #[test]
    fn fixes_per_diagnostic_do_work_in_proportion() {
        use crate::batch::{BatchFile, Options, analyse};
        // As `check --format json` asks: no formatter verdict.
        let opts = Options {
            fixes: true,
            verdict: false,
            shacl: false,
            ..Options::default()
        };
        let work = |n: usize| {
            let text = format!(
                "SELECT * {{ {}}}\n",
                "?s foaf:x ?o ; dcterms:y ?p .\n".repeat(n)
            );
            let files = [BatchFile::named("q.rq", text, false)];
            FIXER_WORK.with(|w| w.set(0));
            let r = analyse(&files, &Default::default(), &opts);
            let fixed = r.files[0].problems.iter().filter(|p| !p.fixes.is_empty());
            assert_eq!(fixed.count(), 2 * n);
            FIXER_WORK.with(|w| w.get())
        };
        let counts: Vec<usize> = [1_000, 2_000, 4_000].map(work).to_vec();
        for pair in counts.windows(2) {
            assert!(
                pair[1] as f64 <= 2.05 * pair[0] as f64,
                "work for 1,000, 2,000 and 4,000 lines: {counts:?}"
            );
        }
    }

    /// A1/A1/A1-13: a spelling fix is made for the IRI the name had. After
    /// the `PREFIX` line binds another namespace, the same bytes name
    /// another term, which has no such finding: no fix.
    #[test]
    fn a_spelling_fix_of_an_older_prefix_binding_gets_no_fix() {
        let query = |ns: &str| format!("PREFIX s: <{ns}> SELECT * {{ ?x s:nam ?y }}\n");
        let (schema, other) = (query("http://schema.org/"), query("http://schemb.org/"));
        assert_eq!(replayed(&schema, &other), Vec::<String>::new());
        assert_eq!(replayed(&schema, &schema), ["Change to 's:name'"]);
    }

    /// A `PREFIX` line after the use does not declare it: no fix puts one
    /// there. Without an operation the prologue's last declaration can
    /// follow the use; "fix all" added the line and removed it as unused,
    /// on every run (chaos, seed 1592590353, iterations 1071 and 1783).
    #[test]
    fn no_declaration_is_added_after_its_use() {
        let text = "foaf:x\nVERSION \"1.2\"\n";
        assert_eq!(replayed(text, text), Vec::<String>::new());
        let before = "VERSION \"1.2\"\nfoaf:x\n";
        assert_eq!(
            replayed(before, before),
            ["Add PREFIX foaf: <http://xmlns.com/foaf/0.1/>"]
        );
        // Nor does "Add all missing prefixes": it declares only those
        // first used after its line, and needs two.
        let all = |text: &str| {
            let titles = replayed(text, text);
            titles
                .into_iter()
                .filter(|t| t.starts_with("Add all"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            all("foaf:x\nschema:y\nVERSION \"1.2\"\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            all("foaf:x\nVERSION \"1.2\"\nschema:y dcterms:z foaf:w\n"),
            ["Add all missing prefixes (2)"]
        );
    }

    /// A1/A1/A1-11: the rewrite actions of a query with N prefixes and N
    /// full IRIs they shorten take time in proportion to N, offered (the
    /// lazy action stops at the first IRI) or with every edit. N = 500
    /// and 1,000; short runs, the best of five each; at most 2.2 times
    /// plus a millisecond.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_code_actions_with_many_prefixes_and_iris_are_linear() {
        let time = |n: usize, lazy: bool| {
            let uri = "file:///q.rq";
            let mut text: String = (0..n)
                .map(|i| format!("PREFIX p{i}: <http://example.org/p{i}/>\n"))
                .collect();
            text.push_str("SELECT * { VALUES ?x { ");
            for i in 0..n {
                text.push_str(&format!("<http://example.org/p{i}/x> "));
            }
            text.push_str("} }\n");
            let q = SparqlAnalysis::new(uri.into(), &text, Arc::new(PrefixMap::default()));
            let (k, enc) = (Knowledge::default(), Encoding::Utf8);
            let params = CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri.parse().unwrap(),
                },
                range: Range::default(),
                context: CodeActionContext {
                    only: Some(vec![CodeActionKind::REFACTOR_REWRITE]),
                    ..Default::default()
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            };
            let run = || {
                let t = std::time::Instant::now();
                let got = code_actions(&q, &k, enc, &params, lazy);
                (t.elapsed(), got.len())
            };
            let (took, offered) = (0..5).map(|_| run()).min().unwrap();
            assert_eq!(offered, 1);
            took.as_secs_f64() * 1e3
        };
        for lazy in [true, false] {
            let (small, large) = (time(500, lazy), time(1_000, lazy));
            assert!(
                large <= 2.2 * small + 1.0,
                "lazy {lazy}: 500 pairs {small:.2} ms, 1,000 {large:.2} ms"
            );
        }
    }

    /// A diagnostic made for an older query gets no fix.
    #[test]
    fn a_diagnostic_of_an_older_query_gets_no_fix() {
        let none = Vec::<String>::new();
        let unused = "PREFIX p: <urn:p:>\nSELECT * { ?s ?p 1 }\n";
        // The line is shorter now, then long enough but no declaration.
        assert_eq!(replayed(unused, "ASK {}\n"), none);
        assert_eq!(replayed("SELECT * { foaf:x ?p 1 }\n", "ASK {}\n"), none);
        assert_eq!(replayed(unused, "SELECT * { ?s ?p 1 }\n"), none);
        // The same span, but it binds another namespace than the first.
        assert_eq!(
            replayed(
                "PREFIX a: <urn:a:>\nPREFIX a: <urn:a:>\nASK { a:s ?p 1 }\n",
                "PREFIX a: <urn:a:>\nPREFIX a: <urn:b:>\nASK { a:s ?p 1 }\n"
            ),
            none
        );
        // The same span, but the prefix is used now.
        assert_eq!(
            replayed(unused, "PREFIX p: <urn:p:>\nSELECT * { p:s ?p 1 }\n"),
            none
        );
        // The same span, but the prefix is declared now.
        assert_eq!(
            replayed(
                "# namespace\nSELECT * { foaf:x ?p 1 }\n",
                "PREFIX foaf: <https://example.org/custom/>\nSELECT * { foaf:x ?p 1 }\n"
            ),
            none
        );
        // Other text of the same length where the term was.
        let rdfs = "PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>\n";
        let misspelt = format!("{rdfs}SELECT * {{ ?s rdfs:labl ?o }}\n");
        assert_eq!(
            replayed(
                &misspelt,
                &format!("{rdfs}SELECT * {{ ?s <urn:abc> ?o }}\n")
            ),
            none
        );
        // The text it was made for still gets its fixes.
        assert_eq!(replayed(unused, unused), ["Remove unused prefix"]);
        assert_eq!(replayed(&misspelt, &misspelt), ["Change to 'rdfs:label'"]);
        let undeclared = "SELECT * { foaf:x ?p 1 }\n";
        assert_eq!(
            replayed(undeclared, undeclared),
            ["Add PREFIX foaf: <http://xmlns.com/foaf/0.1/>"]
        );
    }
}
