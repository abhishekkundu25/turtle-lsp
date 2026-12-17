//! Completion in SPARQL documents.
//!
//! What is offered depends on where the cursor is, from the structure:
//!
//! - at the top level: query forms, update operations, `PREFIX` and `BASE`
//!   before any operation (or after the `;` that ends one); `WHERE`, `FROM`
//!   after a projection; solution modifiers after the `WHERE` group; the
//!   words that continue an update operation;
//! - in a subquery's own braces: `WHERE`, then the solution modifiers;
//! - in a group: graph pattern keywords where a triple pattern may start,
//!   then prefixes and terms (the Turtle candidates and ranking: classes
//!   after `a`, properties in predicate position, ranked by the subject's
//!   `a` classes written in the group, by `rdfs:domain` and SHACL);
//! - in an expression (as the lexer reads it): built-in functions (and
//!   aggregates in a projection or a solution modifier, a subquery's too);
//! - after `?` or `$`: the document's variables, with the typed sigil.
//!
//! Nothing is offered inside a string, an IRI or a comment. Accepting a term
//! whose prefix is not declared adds its `PREFIX` line.

use super::actions::Tails;
use super::edits::add_prefix;
use crate::analysis::{Encoding, SparqlAnalysis};
use crate::features::completion::{
    self as rdf, Candidate, Slot, fuzzy, may_match, ranking, ranking::Subject,
};
use crate::knowledge::Knowledge;
use crate::sparql::lexer::{self, AGGREGATES, Token, TokenKind};
use crate::sparql::{GroupId, GroupKind, OperationKind, Structure, TermRef, TriplePattern};
use crate::syntax::lexer::is_pn_chars;
use crate::syntax::{Iri, PrefixMap, RDF_TYPE, Span};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};

const QUERY_FORMS: &[&str] = &["SELECT", "CONSTRUCT", "ASK", "DESCRIBE"];
const UPDATE_FORMS: &[&str] = &[
    "INSERT DATA",
    "DELETE DATA",
    "DELETE WHERE",
    "INSERT",
    "DELETE",
    "WITH",
    "LOAD",
    "CLEAR",
    "DROP",
    "CREATE",
    "ADD",
    "MOVE",
    "COPY",
];
const PROLOGUE: &[&str] = &["PREFIX", "BASE"];
const PATTERN: &[&str] = &[
    "OPTIONAL", "FILTER", "BIND", "VALUES", "MINUS", "GRAPH", "SERVICE", "LATERAL",
];
const MODIFIERS: &[&str] = &[
    "GROUP BY", "HAVING", "ORDER BY", "LIMIT", "OFFSET", "VALUES",
];
const EXPRESSION: &[&str] = &["NOT EXISTS", "EXISTS", "IN", "NOT IN", "true", "false"];

/// Where the cursor is.
enum Context {
    /// Outside any group and expression, with the keywords that fit there.
    Top(Vec<&'static str>),
    /// In a group: a term in `slot`, with the keywords that fit there.
    Group(Slot, Vec<&'static str>),
    /// In an expression; `aggregates` in a projection, `HAVING` or `ORDER BY`.
    Expression { aggregates: bool },
}

pub(crate) fn completion(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    params: &CompletionParams,
) -> Option<CompletionResponse> {
    completion_at(q, k, enc, params.text_document_position.position)
}

pub(crate) fn completion_at(
    q: &SparqlAnalysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
) -> Option<CompletionResponse> {
    let text = q.text();
    let offset = q.offset(enc, pos)? as usize;
    let empty = || Some(CompletionResponse::Array(vec![]));
    let toks = q.doc.tokens();
    if in_literal(q, toks, offset) {
        return empty();
    }
    let i = toks.partition_point(|t| (t.span.start as usize) < offset);
    // The tokens a completion replaces: names, variables and words.
    let replaceable = |t: &Token| match t.kind {
        TokenKind::PName
        | TokenKind::Var
        | TokenKind::Keyword
        | TokenKind::Function
        | TokenKind::A
        | TokenKind::Boolean
        | TokenKind::BlankNode => true,
        // A word that is no keyword, or a blank node's `_:` with no label.
        TokenKind::Error => {
            let t = t.text(text);
            t.starts_with(char::is_alphabetic) || t == "_:"
        }
        _ => false,
    };
    // One the cursor is in or at the end of is what is typed: from its
    // start, replaced to its end. Else a `?` or `$` alone starts a
    // variable; with nothing typed, a name that starts at the cursor is
    // replaced (not a variable: its sigil is no part of what is typed).
    let at = i
        .checked_sub(1)
        .map(|i| &toks[i])
        .filter(|t| offset <= t.span.end as usize && replaceable(t));
    let (start, end, sigil) = match at {
        Some(t) => (
            t.span.start as usize,
            t.span.end as usize,
            t.kind == TokenKind::Var,
        ),
        None => {
            // `$` starts a variable; so does `?`, but where it is the path
            // modifier of the term before it.
            let sigil = offset > 0
                && match text.as_bytes()[offset - 1] {
                    b'$' => true,
                    b'?' => {
                        let after_term = text[..offset - 1]
                            .chars()
                            .next_back()
                            .is_some_and(|c| is_pn_chars(c) || matches!(c, ':' | ')' | '>'));
                        !after_term || !modifies_a_path(q.doc.structure(), offset as u32)
                    }
                    _ => false,
                };
            let next = toks.get(i).filter(|t| {
                !sigil
                    && t.span.start as usize == offset
                    && t.kind != TokenKind::Var
                    && replaceable(t)
            });
            let start = if sigil { offset - 1 } else { offset };
            (start, next.map_or(offset, |t| t.span.end as usize), sigil)
        }
    };
    let typed = &text[start..offset];
    let replace = q.range(enc, Span::new(start as u32, end as u32));
    let prefixes = crate::features::prefixes::Scope::in_query(q, start as u32);
    let st = q.doc.structure();

    let mut cands: Vec<Candidate> = Vec::new();
    let mut incomplete = true;
    let mut ranked = ranking::Ranking::default();
    let mut slot = Slot::Object;
    let mut expression = false;
    // On the label of a `PREFIX` line: the prefix names, and no term.
    // After the label, and after `BASE`, the IRI goes: nothing is offered.
    let mut before = toks[..toks.partition_point(|t| t.span.end as usize <= start)]
        .iter()
        .rev()
        .filter(|t| t.kind != TokenKind::Comment);
    let prev = before.next();
    let label = prev.is_some_and(|p| keyword_of(q, p) == Some("PREFIX"));
    let iri = prev.is_some_and(|p| match keyword_of(q, p) {
        Some("BASE") => true,
        _ => {
            p.kind == TokenKind::PName
                && before
                    .next()
                    .is_some_and(|b| keyword_of(q, b) == Some("PREFIX"))
        }
    });
    if iri && !sigil {
        return empty();
    }
    // After `AS` only a variable goes; `IN` and `NOT IN` follow an operand.
    if !sigil && prev.is_some_and(|p| keyword_of(q, p) == Some("AS")) {
        return empty();
    }
    let operand = prev.is_some_and(|p| {
        is_punct(q, p, ")")
            || matches!(
                p.kind,
                TokenKind::Var
                    | TokenKind::Iri
                    | TokenKind::PName
                    | TokenKind::String
                    | TokenKind::Number
                    | TokenKind::Boolean
            )
    });

    if sigil {
        variables(&mut cands, st, typed, Span::new(start as u32, end as u32));
    } else if label {
        rdf::prefix_names(&mut cands, typed, &prefixes);
    } else if let Some((pfx, local)) = typed.split_once(':') {
        let ctx = context(q, start as u32);
        if let Context::Group(s, _) = ctx {
            slot = s;
        }
        // Ranked first: the list is cut around what the ranking moves up.
        ranked = rank(q, k, start as u32, slot, typed, &prefixes);
        let promoted = |i: Iri| ranked.iris.contains_key(&i);
        let best = rdf::Best {
            typed,
            promoted: &promoted,
        };
        let Some(c) = rdf::prefixed_terms(k, pfx, local, slot, &prefixes, Some(best), &rdf::any)
        else {
            return empty();
        };
        cands = c;
        incomplete = false;
    } else {
        match context(q, start as u32) {
            Context::Top(words) => keywords(&mut cands, &words, typed),
            Context::Expression { aggregates } => {
                expression = true;
                functions(&mut cands, typed, aggregates);
                let fit = |w: &&str| operand || !w.ends_with("IN");
                let words: Vec<_> = EXPRESSION.iter().copied().filter(fit).collect();
                keywords(&mut cands, &words, typed);
                if aggregates {
                    keywords(&mut cands, &["AS"], typed);
                }
                if !typed.is_empty() {
                    rdf::prefix_candidates(&mut cands, typed, &prefixes, "PREFIX", false);
                }
            }
            Context::Group(s, words) => {
                slot = s;
                keywords(&mut cands, &words, typed);
                rdf::prefix_candidates(&mut cands, typed, &prefixes, "PREFIX", true);
                ranked = rank(q, k, start as u32, slot, typed, &prefixes);
                let promoted = |i: Iri| ranked.iris.contains_key(&i);
                let best = rdf::Best {
                    typed,
                    promoted: &promoted,
                };
                rdf::described_candidates(&mut cands, typed, slot, k, &prefixes, Some(best));
                rdf::local_name_candidates(&mut cands, typed, slot, &prefixes, &rdf::any);
            }
        }
    }

    incomplete |= rdf::finish(&mut cands, ranked, slot, typed, k, &prefixes, None);
    let nl = crate::syntax::names::newline(q.text());
    let tails = Tails::default();
    let mut items = rdf::items(cands, replace, &prefixes, "PREFIX", |p, ns| {
        let mut e = add_prefix(q, enc, p, ns, &tails)?;
        e.new_text = e.new_text.replace('\n', nl);
        Some(e)
    });
    // A keyword of two words before its own second word writes its first;
    // what stands between them stays.
    let after = &toks[toks.partition_point(|t| (t.span.start as usize) < end)..];
    if let Some(next) = after.iter().find(|t| t.kind != TokenKind::Comment) {
        let word = next.text(text);
        for item in &mut items {
            if let (Some((first, second)), Some(CompletionTextEdit::Edit(e))) =
                (item.label.split_once(' '), &mut item.text_edit)
                && item.kind == Some(CompletionItemKind::KEYWORD)
                && second.eq_ignore_ascii_case(word)
            {
                e.new_text = first.to_string();
            }
        }
        // In an expression an item fits the token after it: before a `(`
        // a function's name; before an operand nothing, but such a
        // keyword's first word.
        let starts = match next.kind {
            TokenKind::Var | TokenKind::Iri | TokenKind::PName | TokenKind::Function => true,
            TokenKind::String | TokenKind::Number | TokenKind::Boolean => true,
            _ => matches!(keyword_of(q, next), Some("EXISTS" | "NOT")),
        };
        if expression && is_punct(q, next, "(") {
            items.retain(|i| i.kind == Some(CompletionItemKind::FUNCTION));
        } else if expression && starts {
            items.retain(|i| i.label.contains(' ') && Some(i.label.as_str()) != new_text(i));
        }
    }
    // Only a name character joins a SPARQL word (`?price-1` subtracts).
    if text[end..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
        rdf::spaced(&mut items, replace, text, end);
    }
    Some(CompletionResponse::List(CompletionList {
        is_incomplete: incomplete,
        items,
    }))
}

/// The text `item` writes.
fn new_text(item: &CompletionItem) -> Option<&str> {
    match &item.text_edit {
        Some(CompletionTextEdit::Edit(e)) => Some(&e.new_text),
        _ => None,
    }
}

/// Term items are resolved by the Turtle resolver (they carry `data.iri`).
pub(crate) fn resolve_completion(item: CompletionItem, k: &Knowledge) -> CompletionItem {
    rdf::resolve(item, k)
}

// ---- candidates ----

fn keywords(cands: &mut Vec<Candidate>, words: &[&'static str], typed: &str) {
    for w in words {
        if starts_with_ignore_case(w, typed) && !cands.iter().any(|c| c.label == *w) {
            cands.push(Candidate::plain(
                w.to_string(),
                CompletionItemKind::KEYWORD,
                "keyword".into(),
                1,
            ));
        }
    }
}

fn functions(cands: &mut Vec<Candidate>, typed: &str, aggregates: bool) {
    for (w, kind) in lexer::words() {
        if kind != TokenKind::Function || !starts_with_ignore_case(w, typed) {
            continue;
        }
        let aggregate = AGGREGATES.contains(&w);
        if aggregate && !aggregates {
            continue;
        }
        cands.push(Candidate::plain(
            w.to_string(),
            CompletionItemKind::FUNCTION,
            if aggregate { "aggregate" } else { "function" }.into(),
            0,
        ));
    }
}

/// The variables of the document matching `typed` (sigil included), except
/// the occurrence being typed at `at`.
fn variables(cands: &mut Vec<Candidate>, st: &Structure, typed: &str, at: Span) {
    let (sigil, name) = typed.split_at(1);
    let mut seen: FxHashSet<&str> = FxHashSet::default();
    for v in &st.vars {
        if v.span == at || !fuzzy(name, &v.name) || !seen.insert(&v.name) {
            continue;
        }
        cands.push(Candidate::plain(
            format!("{sigil}{}", v.name),
            CompletionItemKind::VARIABLE,
            "variable".into(),
            0,
        ));
    }
}

/// Whether the `?` that ends at `at` is the path modifier of a predicate
/// whose object follows it.
fn modifies_a_path(st: &Structure, at: u32) -> bool {
    st.triples.iter().any(|t| {
        t.predicate.is_some_and(|p| p.end == at) && t.object.is_some_and(|o| o.start >= at)
    })
}

fn starts_with_ignore_case(word: &str, typed: &str) -> bool {
    word.len() >= typed.len()
        && word.is_char_boundary(typed.len())
        && word[..typed.len()].eq_ignore_ascii_case(typed)
}

// ---- where the cursor is ----

/// Inside a string, an IRI (closed or still being typed) or a comment.
fn in_literal(q: &SparqlAnalysis, toks: &[Token], offset: usize) -> bool {
    let text = q.text();
    let o = offset as u32;
    let i = toks.partition_point(|t| t.span.end < o);
    if let Some(t) = toks.get(i).filter(|t| t.span.start < o) {
        let open_ended = match t.kind {
            TokenKind::Comment => true,
            // An unterminated string.
            TokenKind::Error => text[t.span.start as usize..].starts_with(['"', '\'']),
            _ => false,
        };
        let inside = o < t.span.end || open_ended;
        if inside && matches!(t.kind, TokenKind::String | TokenKind::Iri) || open_ended {
            return true;
        }
    }
    // An IRI not closed yet: no whitespace or `>` since a `<` token (not
    // one inside `<<`) that the lexer read as no comparison.
    let line_start = crate::syntax::lines::line_start(text, offset);
    let Some(lt) = text[line_start..offset].rfind('<').map(|p| line_start + p) else {
        return false;
    };
    if text[lt + 1..offset].contains(|c: char| c.is_whitespace() || c == '>') {
        return false;
    }
    let j = toks.partition_point(|t| (t.span.start as usize) < lt);
    toks.get(j)
        .is_some_and(|t| t.span.start as usize == lt && t.kind == TokenKind::Punct && !t.less_than)
}

fn is_punct(q: &SparqlAnalysis, t: &Token, p: &str) -> bool {
    t.kind == TokenKind::Punct && t.text(q.text()) == p
}

fn keyword_of(q: &SparqlAnalysis, t: &Token) -> Option<&'static str> {
    (t.kind == TokenKind::Keyword)
        .then(|| lexer::keyword(t.text(q.text())))
        .flatten()
}

/// The innermost group whose inside (between its braces) holds `at`.
fn open_group(st: &Structure, at: u32) -> Option<GroupId> {
    let end = st.groups.partition_point(|g| g.open.start < at);
    (0..end)
        .rev()
        .find(|&i| {
            let g = &st.groups[i];
            g.open.end <= at && g.close.is_none_or(|c| at <= c.start)
        })
        .map(|i| i as GroupId)
}

fn context(q: &SparqlAnalysis, at: u32) -> Context {
    let st = q.doc.structure();
    let toks = q.doc.tokens();
    let before = &toks[..toks.partition_point(|t| t.span.end <= at)];
    let prev = before.iter().rev().find(|t| t.kind != TokenKind::Comment);
    let group = open_group(st, at);
    let op = st
        .operations
        .iter()
        .rev()
        .find(|o| o.keyword.start < at && prev.is_none_or(|p| !is_punct(q, p, ";")));

    // The lexer knows which parentheses hold an expression, and where a
    // SELECT clause or solution modifier is, a subquery's too.
    let lexed = q.doc.lexer_state(at);
    if lexed.in_expression()
        || prev.is_some_and(|p| matches!(keyword_of(q, p), Some("FILTER" | "HAVING" | "BY")))
    {
        return Context::Expression {
            aggregates: lexed.in_clause() && !in_aggregate(q, before),
        };
    }

    let Some(g) = group else {
        return Context::Top(top_keywords(q, st, op, prev, at));
    };
    // A subquery's own braces hold what a query's top level does.
    if let Some(sel) = st.selects.iter().find(|s| s.group == Some(g)) {
        let where_close = sel
            .where_group
            .and_then(|w| st.groups[w as usize].close.filter(|c| c.end <= at));
        if let Some(c) = where_close {
            return Context::Top(modifiers(q, c.end, at));
        }
        return Context::Top(select_clause(prev.and_then(|p| keyword_of(q, p)), false));
    }
    // After `)`: whether it closes an expression (`FILTER(...)`).
    let closed_expr = prev
        .is_some_and(|p| is_punct(q, p, ")") && q.doc.lexer_state(p.span.start).in_expression());
    let slot = slot_at(q, st, g, prev, closed_expr, at);
    let words: Vec<&'static str> = match st.groups[g as usize].kind {
        GroupKind::Values => vec!["UNDEF"],
        GroupKind::Template | GroupKind::Data => match slot {
            Slot::Subject => vec!["GRAPH"],
            Slot::Predicate => vec!["a"],
            _ => vec![],
        },
        _ => match slot {
            // A pattern starts after `{`, `.`, `}`, a `FILTER( )` or a
            // triple; not after `GRAPH`, `SERVICE` or another keyword, nor
            // as the first term of a bracket.
            Slot::Subject
                if prev.is_none_or(|p| match p.kind {
                    TokenKind::Keyword => false,
                    TokenKind::Punct => !matches!(p.text(q.text()), "(" | "<<(" | "<<"),
                    _ => true,
                }) =>
            {
                let mut w = PATTERN.to_vec();
                if prev.is_some_and(|p| is_punct(q, p, "{")) {
                    w.push("SELECT");
                }
                // `UNION` follows a group of its own (`{ }`, or one after
                // `UNION`), not `OPTIONAL { }` or `GRAPH ?g { }`.
                let closes = |p: &Token| {
                    st.groups.iter().any(|g| {
                        g.close == Some(p.span)
                            && matches!(g.kind, GroupKind::Group | GroupKind::Union)
                    })
                };
                if prev.is_some_and(closes) {
                    w.push("UNION");
                }
                w
            }
            Slot::Predicate => vec!["a"],
            _ => vec![],
        },
    };
    Context::Group(slot, words)
}

/// Whether the place after the tokens `before` is inside an aggregate's
/// parentheses, which hold no aggregate. The walk stops at a brace, a
/// triple's `.` or `SELECT`.
fn in_aggregate(q: &SparqlAnalysis, before: &[Token]) -> bool {
    let mut depth = 0u32;
    for (i, t) in before.iter().enumerate().rev() {
        match (t.kind, t.text(q.text())) {
            (TokenKind::Punct, ")") => depth += 1,
            (TokenKind::Punct, "(") if depth > 0 => depth -= 1,
            (TokenKind::Punct, "(") => {
                let f = before[..i].iter().rfind(|t| t.kind != TokenKind::Comment);
                if f.is_some_and(|f| {
                    f.kind == TokenKind::Function
                        && AGGREGATES
                            .iter()
                            .any(|a| a.eq_ignore_ascii_case(f.text(q.text())))
                }) {
                    return true;
                }
            }
            (TokenKind::Punct, "{" | "}" | ".") => return false,
            _ if keyword_of(q, t) == Some("SELECT") => return false,
            _ => {}
        }
    }
    false
}

fn top_keywords(
    q: &SparqlAnalysis,
    st: &Structure,
    op: Option<&crate::sparql::Operation>,
    prev: Option<&Token>,
    at: u32,
) -> Vec<&'static str> {
    let Some(op) = op else {
        let update_only = prev.is_some_and(|p| is_punct(q, p, ";"));
        let mut w = Vec::new();
        if !update_only {
            w.extend_from_slice(QUERY_FORMS);
        }
        w.extend_from_slice(UPDATE_FORMS);
        w.extend_from_slice(PROLOGUE);
        return w;
    };
    let groups_after: Vec<_> = st
        .groups
        .iter()
        .filter(|g| g.parent.is_none() && g.open.start > op.keyword.start && g.open.start < at)
        .collect();
    let where_close = groups_after
        .iter()
        .filter(|g| g.kind == GroupKind::Where)
        .find_map(|g| g.close.filter(|c| c.end <= at));
    let where_done = where_close.is_some();
    let prev_kw = prev.and_then(|p| keyword_of(q, p));
    match op.kind {
        OperationKind::Select
        | OperationKind::Construct
        | OperationKind::Describe
        | OperationKind::Ask => {
            if let Some(c) = where_close {
                modifiers(q, c.end, at)
            } else if groups_after.iter().all(|g| g.close.is_some()) {
                select_clause(prev_kw, true)
            } else {
                vec![]
            }
        }
        _ if where_done => vec![],
        OperationKind::Load => vec!["SILENT", "INTO", "GRAPH"],
        OperationKind::Clear | OperationKind::Drop => {
            vec!["SILENT", "GRAPH", "DEFAULT", "NAMED", "ALL"]
        }
        OperationKind::Create => vec!["SILENT", "GRAPH"],
        OperationKind::Add | OperationKind::Move | OperationKind::Copy => {
            vec!["SILENT", "TO", "DEFAULT", "GRAPH"]
        }
        _ => match prev_kw {
            Some("INSERT") => vec!["DATA"],
            Some("DELETE") => vec!["DATA", "WHERE"],
            Some("USING") => vec!["NAMED"],
            _ if groups_after.iter().all(|g| g.close.is_some()) => {
                vec!["INSERT", "DELETE", "USING", "WHERE"]
            }
            _ => vec![],
        },
    }
}

/// The keywords of a query's clause before its `WHERE`, after the keyword
/// `prev_kw`: before the projection `DISTINCT` or `REDUCED`; after it
/// `WHERE`, and with a `dataset` clause (not in a subquery) `FROM`, then
/// `NAMED` after `FROM`.
fn select_clause(prev_kw: Option<&str>, dataset: bool) -> Vec<&'static str> {
    match prev_kw {
        Some("SELECT") => vec!["DISTINCT", "REDUCED"],
        Some("DISTINCT" | "REDUCED") => vec![],
        Some("FROM") if dataset => vec!["NAMED"],
        _ if dataset => vec!["WHERE", "FROM"],
        _ => vec!["WHERE"],
    }
}

/// The solution modifiers that may follow those written between `from`
/// and `at`: each comes once, in [`MODIFIERS`]' order (`LIMIT` and
/// `OFFSET` in either).
fn modifiers(q: &SparqlAnalysis, from: u32, at: u32) -> Vec<&'static str> {
    let rank = |w: &str| match w.split(' ').next() {
        Some("GROUP") => 0,
        Some("HAVING") => 1,
        Some("ORDER") => 2,
        Some("LIMIT" | "OFFSET") => 3,
        _ => 4,
    };
    let toks = q.doc.tokens();
    let written: Vec<_> = toks[toks.partition_point(|t| t.span.start < from)..]
        .iter()
        .take_while(|t| t.span.end <= at)
        .filter_map(|t| keyword_of(q, t))
        .filter(|k| MODIFIERS.iter().any(|m| m.split(' ').next() == Some(*k)))
        .collect();
    let last = written.iter().map(|w| rank(w)).max();
    let done = |m: &str| written.iter().any(|w| m.starts_with(w));
    let later = |m: &&str| last.is_none_or(|l| rank(m) >= l) && !done(m);
    MODIFIERS.iter().copied().filter(later).collect()
}

/// The triples of group `g`.
fn group_triples(st: &Structure, g: GroupId) -> impl Iterator<Item = &TriplePattern> {
    st.triples.iter().filter(move |t| t.group == Some(g))
}

fn ref_starting(st: &Structure, at: u32) -> Option<&TermRef> {
    st.refs.iter().find(|r| r.span.start == at)
}

fn is_type_predicate(st: &Structure, span: Span) -> bool {
    ref_starting(st, span.start)
        .is_some_and(|r| r.span == span && r.iri.as_deref() == Some(RDF_TYPE))
}

/// What kind of term belongs after `prev` in group `g`.
fn slot_at(
    q: &SparqlAnalysis,
    st: &Structure,
    g: GroupId,
    prev: Option<&Token>,
    closed_expr: bool,
    at: u32,
) -> Slot {
    let Some(prev) = prev else {
        return Slot::Subject;
    };
    let p = prev.text(q.text());
    match prev.kind {
        TokenKind::A => return Slot::Class,
        TokenKind::Punct => match p {
            "{" | "." | "}" => return Slot::Subject,
            ";" | "[" | "{|" => return Slot::Predicate,
            "^^" => return Slot::Datatype,
            "," => {
                let pred = group_triples(st, g)
                    .filter_map(|t| t.predicate)
                    .filter(|s| s.end <= prev.span.start)
                    .max_by_key(|s| s.start);
                return match pred {
                    Some(s) if is_type_predicate(st, s) => Slot::Class,
                    _ => Slot::Object,
                };
            }
            ")" if closed_expr => return Slot::Subject,
            // Only a property path has these in a pattern.
            "/" | "|" | "^" | "!" => return Slot::Predicate,
            // A path's brackets, or a collection: as the place of the
            // first `(` of a run says.
            "(" => {
                let toks = q.doc.tokens();
                let before = &toks[..toks.partition_point(|t| t.span.end <= prev.span.start)];
                let outer = before
                    .iter()
                    .rev()
                    .find(|t| t.kind != TokenKind::Comment && !is_punct(q, t, "("));
                let at = outer.map_or(0, |t| t.span.end);
                return match slot_at(q, st, g, outer, false, at) {
                    Slot::Predicate => Slot::Predicate,
                    _ => Slot::Object,
                };
            }
            _ => {}
        },
        TokenKind::Keyword => return Slot::Subject,
        _ => {}
    }
    // A term (or the end of `[ ]`, `( )`): where it is in its triple. The
    // word being typed at `at` is not written yet.
    let span = prev.span;
    let unwritten = |s: Option<Span>| s.is_none_or(|s| s.start >= at);
    for t in group_triples(st, g) {
        if t.subject.end == span.end && unwritten(t.predicate) {
            return Slot::Predicate;
        }
        if t.predicate.is_some_and(|s| s.end == span.end) && unwritten(t.object) {
            return if is_type_predicate(st, t.predicate.unwrap()) {
                Slot::Class
            } else {
                Slot::Object
            };
        }
    }
    if group_triples(st, g).any(|t| t.object.is_some_and(|o| o.end == span.end)) {
        return Slot::Subject;
    }
    match prev.kind {
        TokenKind::Var | TokenKind::PName | TokenKind::Iri | TokenKind::BlankNode => {
            Slot::Predicate
        }
        _ => Slot::Subject,
    }
}

// ---- ranking ----

/// The ontology ranking for a term in `slot` at `at`: by the subject's
/// classes in predicate position, by the predicate (and subject) in object
/// position.
fn rank(
    q: &SparqlAnalysis,
    k: &Knowledge,
    at: u32,
    slot: Slot,
    typed: &str,
    prefixes: &PrefixMap,
) -> ranking::Ranking {
    let st = q.doc.structure();
    let Some(g) = open_group(st, at) else {
        return ranking::Ranking::default();
    };
    let refs: FxHashMap<u32, &TermRef> = st.refs.iter().map(|r| (r.span.start, r)).collect();
    let iri_at = |s: Span| {
        refs.get(&s.start)
            .filter(|r| r.span == s)
            .and_then(|r| r.iri.as_deref())
    };
    // The triple the cursor is in: the last one of the group starting before
    // it, outside `[ ]` (whose triples start with the brackets).
    let text = q.text();
    let triple = group_triples(st, g)
        .filter(|t| t.subject.start < at && !t.quoted)
        .filter(|t| !text[t.subject.start as usize..].starts_with('['))
        .max_by_key(|t| t.subject.start);
    let Some(triple) = triple else {
        return ranking::Ranking::default();
    };
    let subject_text = &text[triple.subject.start as usize..triple.subject.end as usize];
    let subject_iri = iri_at(triple.subject).and_then(Iri::get);
    let mut types: Vec<Iri> = Vec::new();
    if let Some(i) = subject_iri {
        types.extend(k.types(&i));
    }
    // `?s a ex:C` (or `rdf:type`) written in this group or around it.
    let same_subject = |t: &TriplePattern| {
        let s = &text[t.subject.start as usize..t.subject.end as usize];
        match (
            subject_text.strip_prefix(['?', '$']),
            s.strip_prefix(['?', '$']),
        ) {
            (Some(a), Some(b)) => a == b,
            (None, None) => {
                iri_at(t.subject).is_some() && iri_at(t.subject) == iri_at(triple.subject)
            }
            _ => false,
        }
    };
    let mut chain = Some(g);
    while let Some(c) = chain {
        for t in group_triples(st, c) {
            if let (Some(p), Some(o)) = (t.predicate, t.object)
                && iri_at(p) == Some(RDF_TYPE)
                && same_subject(t)
                && let Some(class) = iri_at(o).and_then(Iri::get)
                && !types.contains(&class)
            {
                types.push(class);
            }
        }
        let group = &st.groups[c as usize];
        chain = group
            .parent
            .filter(|&p| st.groups[p as usize].scope == group.scope);
    }
    let subjects = [Subject {
        types,
        path: Vec::new(),
    }];
    match slot {
        Slot::Predicate => ranking::predicates_for(k, &subjects, prefixes),
        Slot::Object => {
            let Some(pred) = triple
                .predicate
                .filter(|p| p.end <= at)
                .and_then(iri_at)
                .and_then(Iri::get)
            else {
                return ranking::Ranking::default();
            };
            ranking::objects_for(k, pred, &subjects, subject_iri, prefixes, &|iri| {
                may_match(&iri, typed, prefixes)
            })
        }
        _ => ranking::Ranking::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Analysis;
    use crate::knowledge::Source;
    use std::sync::Arc;

    const ONTOLOGY: &str = "@prefix ex: <http://e/> .\n\
        @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
        ex:Person a owl:Class .\n\
        ex:Org a owl:Class .\n\
        ex:worksFor a owl:ObjectProperty ; rdfs:domain ex:Person ; rdfs:range ex:Org .\n\
        ex:name a owl:DatatypeProperty .\n\
        ex:acme a ex:Org .\n\
        ex:zed a ex:Org .\n";

    /// The labels offered at `|` in `text`.
    fn offered(text: &str) -> Vec<String> {
        items(text).into_iter().map(|i| i.label).collect()
    }

    /// The items offered at `|` in `text`.
    fn items(text: &str) -> Vec<lsp_types::CompletionItem> {
        items_at(text, "|")
    }

    /// The items offered at `cursor` in `text`.
    fn items_at(text: &str, cursor: &str) -> Vec<lsp_types::CompletionItem> {
        let at = text.find(cursor).unwrap();
        let text = text.replacen(cursor, "", 1);
        let q = SparqlAnalysis::new("file:///q.rq".into(), &text, Arc::new(PrefixMap::default()));
        let mut k = Knowledge::default();
        let a = Arc::new(Analysis::new(
            "file:///o.ttl".into(),
            ONTOLOGY,
            Arc::new(PrefixMap::default()),
            true,
        ));
        k.set("file:///o.ttl", Source::Open, a);
        let params = CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier {
                    uri: "file:///q.rq".parse().unwrap(),
                },
                position: q.position(Encoding::Utf16, at as u32),
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
            context: None,
        };
        match completion(&q, &k, Encoding::Utf16, &params) {
            Some(CompletionResponse::List(l)) => l.items,
            Some(CompletionResponse::Array(a)) => a,
            None => vec![],
        }
    }

    /// Neon review: an item written where a token starts at the cursor is
    /// spaced from it, not joined to it (`STR2020`), as in Turtle.
    #[test]
    fn an_item_is_not_joined_to_the_token_at_the_cursor() {
        let new_text = |text: &str, label: &str| {
            let items = items(text);
            let item = items.iter().find(|i| i.label == label);
            match item.and_then(|i| i.text_edit.clone()) {
                Some(CompletionTextEdit::Edit(e)) => e.new_text,
                other => panic!("{text}: {label}: {other:?}"),
            }
        };
        let with = "PREFIX ex: <http://e/>\nSELECT * WHERE {";
        // (Before an operand in an expression nothing fits, `STR 2020`.)
        let q = format!("{with} ?s ?p ?o }}");
        assert_eq!(new_text(&format!("{q} |10"), "LIMIT"), "LIMIT ");
        // A prefix is half a name; before a delimiter, no space.
        assert_eq!(
            new_text(&format!("{with} ?s ?p ( |2020 ) }}"), "ex:"),
            "ex:"
        );
        assert_eq!(new_text(&format!("{with} FILTER(|) }}"), "STR"), "STR");
    }

    /// Oracle finding S1: in a `PREFIX` line after its label, and after
    /// `BASE`, only the IRI fits: no keyword is offered.
    #[test]
    fn nothing_is_offered_where_a_prologue_iri_goes() {
        for text in [
            "PREFIX ex: |<http://example.org/>\nSELECT * { ?s ?p ?o }",
            "PREFIX ex: |",
            "BASE |<http://example.org/>\nSELECT * { ?s ?p ?o }",
            "BASE |",
        ] {
            assert_eq!(offered(text), Vec::<String>::new(), "{text}");
        }
        // After the IRI, the prologue goes on.
        let o = offered("PREFIX ex: <http://example.org/>\n|");
        assert!(o.iter().any(|l| l == "SELECT"), "{o:?}");
    }

    /// Oracle finding S2: before the projection only `DISTINCT` or
    /// `REDUCED`; `NAMED` only after `FROM` or `USING`.
    #[test]
    fn the_select_clause_takes_its_keywords_in_order() {
        let has = |text: &str, yes: &[&str], no: &[&str]| {
            let o = offered(text);
            for w in yes {
                assert!(o.iter().any(|l| l == w), "{w} in {text}: {o:?}");
            }
            for w in no {
                assert!(!o.iter().any(|l| l == w), "no {w} in {text}: {o:?}");
            }
        };
        has(
            "SELECT | ?s WHERE { ?s ?p ?o }",
            &["DISTINCT"],
            &["WHERE", "FROM", "NAMED"],
        );
        has(
            "SELECT DISTINCT | ?s WHERE { ?s ?p ?o }",
            &[],
            &["WHERE", "FROM", "NAMED"],
        );
        has(
            "SELECT ?s | WHERE { ?s ?p ?o }",
            &["WHERE", "FROM"],
            &["NAMED", "DISTINCT"],
        );
        has(
            "SELECT ?s FROM | WHERE { ?s ?p ?o }",
            &["NAMED"],
            &["WHERE"],
        );
        has(
            "DELETE { ?s ?p ?o } | WHERE { ?s ?p ?o }",
            &["USING", "WHERE"],
            &["NAMED"],
        );
        has(
            "DELETE { ?s ?p ?o } USING | WHERE { ?s ?p ?o }",
            &["NAMED"],
            &["WHERE"],
        );
        // Neon review: a subquery's SELECT clause, by the same rule, with
        // no dataset clause.
        let sub = |s: &str| format!("SELECT * WHERE {{ {{ {s} }} }}");
        has(
            &sub("SELECT | ?s WHERE { ?s ?p ?o }"),
            &["DISTINCT", "REDUCED"],
            &["WHERE", "FROM", "NAMED"],
        );
        has(
            &sub("SELECT DISTINCT | ?s WHERE { ?s ?p ?o }"),
            &[],
            &["WHERE", "FROM", "NAMED"],
        );
        has(
            &sub("SELECT ?s | WHERE { ?s ?p ?o }"),
            &["WHERE"],
            &["FROM", "NAMED", "DISTINCT"],
        );
        has(
            &sub("SELECT ?s WHERE { ?s ?p ?o } |"),
            &["LIMIT"],
            &["WHERE", "FROM"],
        );
    }

    /// Oracle findings S4 and S6: after `AS` only a variable goes; `IN`
    /// and `NOT IN` follow an operand.
    #[test]
    fn an_expression_takes_what_the_token_before_allows() {
        assert_eq!(
            offered("SELECT (COUNT(?o) AS |?n) WHERE { ?s ?p ?o }"),
            Vec::<String>::new()
        );
        for text in [
            "SELECT * WHERE { ?s ?p ?o FILTER(|?o) }",
            "SELECT * WHERE { ?s ?p ?o FILTER NOT| EXISTS { ?s ?p ?o } }",
            "SELECT * WHERE { ?s ?p ?o } GROUP BY |?s",
            "SELECT * WHERE { ?s ?p ?o } ORDER BY DESC(|?s)",
        ] {
            let o = offered(text);
            assert!(
                !o.iter().any(|l| l == "IN" || l == "NOT IN"),
                "{text}: {o:?}"
            );
        }
        let o = offered("SELECT * WHERE { ?s ?p ?o FILTER(?o |) }");
        assert!(o.iter().any(|l| l == "NOT IN"), "{o:?}");
        let o = offered("SELECT * WHERE { ?s ?p ?o FILTER NOT| EXISTS { ?s ?p ?o } }");
        assert!(o.iter().any(|l| l == "NOT EXISTS"), "{o:?}");
    }

    /// Oracle finding S3: an aggregate holds no aggregate.
    #[test]
    fn an_aggregate_holds_no_aggregate() {
        for text in [
            "SELECT (COUNT(|) AS ?n) WHERE { ?s ?p ?o }",
            "SELECT (COUNT(STR(|)) AS ?n) WHERE { ?s ?p ?o }",
            // Neon review: a comment between the name and its `(`.
            "SELECT (COUNT # c\n(|) AS ?n) WHERE { ?s ?p ?o }",
        ] {
            let o = offered(text);
            assert!(
                !o.iter().any(|l| l == "SUM" || l == "COUNT"),
                "{text}: {o:?}"
            );
            assert!(o.iter().any(|l| l == "STR"), "{text}: {o:?}");
        }
        let o = offered("SELECT (STR(|) AS ?n) WHERE { ?s ?p ?o }");
        assert!(o.iter().any(|l| l == "SUM"), "{o:?}");
    }

    /// Oracle (PR 11): an expression item fits the token after it: before
    /// a `(` only a function's name, before an operand nothing (but a
    /// keyword of two words before its second word).
    #[test]
    fn an_expression_item_fits_the_token_after_it() {
        let q = "SELECT ?s (COUNT(?o) AS ?n) WHERE { ?s ?p ?o }";
        let rows: &[(String, &[&str], &[&str])] = &[
            (format!("{q} ORDER BY |DESC(?n)"), &["STR"], &["AS", "true"]),
            (
                "SELECT ?s (|COUNT(?o) AS ?n) WHERE { ?s ?p ?o }".into(),
                &["SUM"],
                &["AS", "true"],
            ),
            (
                "SELECT ?s (COUNT(|?o) AS ?n) WHERE { ?s ?p ?o }".into(),
                &[],
                &["CONCAT", "COALESCE", "true"],
            ),
            (
                "SELECT * WHERE { ?s ?p ?o FILTER |NOT EXISTS { ?s ?p ?o } }".into(),
                &["NOT EXISTS"],
                &["CONCAT", "true", "EXISTS"],
            ),
            (format!("{q} GROUP BY |?s"), &[], &["CONCAT", "true", "AS"]),
            (
                format!("{q} ORDER BY DESC(|?n)"),
                &[],
                &["CONCAT", "COALESCE", "AS"],
            ),
        ];
        let mut wrong = Vec::new();
        for (text, want, not) in rows {
            let o = offered(text);
            let has = |w: &&&str| o.iter().any(|l| l == **w);
            let missing: Vec<_> = want.iter().filter(|w| !has(w)).collect();
            let offered: Vec<_> = not.iter().filter(has).collect();
            if !missing.is_empty() || !offered.is_empty() {
                wrong.push(format!("{text}: missing {missing:?}, offered {offered:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Oracle (PR 11): the solution modifiers come in their order: none
    /// before the last one written.
    #[test]
    fn the_solution_modifiers_come_in_their_order() {
        let q = "SELECT ?s WHERE { ?s ?p ?o }";
        for (text, want, not) in [
            (
                format!("{q} GROUP BY ?s ORDER BY DESC(?s) |"),
                &["LIMIT"][..],
                &["GROUP BY", "ORDER BY", "HAVING"][..],
            ),
            (format!("{q} GROUP BY ?s |"), &["ORDER BY"], &["GROUP BY"]),
            (
                format!("{q} GROUP BY ?s |ORDER BY DESC(?s)"),
                &["ORDER BY"],
                &["GROUP BY"],
            ),
            (
                format!("{q} LIMIT 1 |"),
                &["OFFSET"],
                &["LIMIT", "ORDER BY"],
            ),
            (format!("{q} |"), &["GROUP BY", "LIMIT"], &[]),
        ] {
            let o = offered(&text);
            for w in want {
                assert!(o.iter().any(|l| l == w), "{w} in {text}: {o:?}");
            }
            for w in not {
                assert!(!o.iter().any(|l| l == w), "no {w} in {text}: {o:?}");
            }
        }
    }

    /// Oracle finding S5: `UNION` follows a group `{ }` of its own, and
    /// nothing else (not `OPTIONAL { }`, not a triple, not the `{`).
    #[test]
    fn union_follows_a_group() {
        for text in [
            "SELECT * WHERE { | ?s ?p ?o }",
            "SELECT * WHERE { ?s ?p ?o . | }",
            "SELECT * WHERE { OPTIONAL { ?s ?p ?o } | }",
            "SELECT * WHERE { GRAPH ?g { ?s ?p ?o } | }",
        ] {
            let o = offered(text);
            assert!(!o.iter().any(|l| l == "UNION"), "{text}: {o:?}");
        }
        for text in [
            "SELECT * WHERE { { ?s ?p ?o } | }",
            "SELECT * WHERE { { ?s ?p ?o } UNION { ?s ?p ?o } | }",
        ] {
            let o = offered(text);
            assert!(o.iter().any(|l| l == "UNION"), "{text}: {o:?}");
        }
    }

    #[test]
    fn no_prefix_is_added_where_its_iri_would_read_as_less_than() {
        let import = |text: &str| {
            let items = items(text);
            let foaf = items.iter().find(|i| i.label.starts_with("foaf:")).unwrap();
            foaf.additional_text_edits.is_some()
        };
        assert!(import("VERSION '1.2'\nSELECT * WHERE { ?s foaf:na| }\n"));
        // In an unclosed `BIND(`, `<` after the string `'1.2'` is the operator.
        assert!(!import(
            "VERSION '1.2'BIND(\nVERSION '1.2'\nSELECT * WHERE { ?s foaf:na| }\n"
        ));
    }

    /// The text at `|` in `text` after accepting the item `label`.
    fn accepted(text: &str, label: &str) -> String {
        let item = items(text)
            .into_iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("no {label}"));
        let Some(CompletionTextEdit::Edit(e)) = item.text_edit else {
            panic!("{label} has no edit")
        };
        let text = text.replace('|', "");
        let q = SparqlAnalysis::new("file:///q.rq".into(), &text, Arc::new(PrefixMap::default()));
        let at = |p| q.offset(Encoding::Utf16, p).unwrap() as usize;
        format!(
            "{}{}{}",
            &text[..at(e.range.start)],
            e.new_text,
            &text[at(e.range.end)..]
        )
    }

    /// The name completed ends where its token does: `-` after it is the
    /// operator.
    #[test]
    fn a_completion_replaces_only_the_name_before_an_operator() {
        assert_eq!(
            accepted(
                "SELECT ?price WHERE { ?s <urn:price> ?price FILTER(?pr|-1 > 10) }",
                "?price"
            ),
            "SELECT ?price WHERE { ?s <urn:price> ?price FILTER(?price-1 > 10) }"
        );
        assert_eq!(
            accepted("SELECT * WHERE { ?s ?p ?o FILTER(STRL|-1 > 0) }", "STRLEN"),
            "SELECT * WHERE { ?s ?p ?o FILTER(STRLEN-1 > 0) }"
        );
    }

    /// With nothing typed, the name, word or blank node that starts at the
    /// cursor is replaced.
    #[test]
    fn with_nothing_typed_the_name_at_the_cursor_is_replaced() {
        for name in ["ex:Per", "Per", "_:b", "_:", "café"] {
            assert_eq!(
                accepted(
                    &format!("PREFIX ex: <http://e/>\nSELECT * WHERE {{ ?s a |{name} }}"),
                    "ex:"
                ),
                "PREFIX ex: <http://e/>\nSELECT * WHERE { ?s a ex: }",
                "{name}"
            );
        }
        assert_eq!(
            accepted("SELECT * WHERE { ?s ?p ?o FILTER(|STRL) }", "STRLEN"),
            "SELECT * WHERE { ?s ?p ?o FILTER(STRLEN) }"
        );
    }

    /// What is typed starts where its token does: not before a `.` that
    /// touches a keyword, not after an escape inside a prefixed name.
    #[test]
    fn the_typed_part_starts_where_the_name_does() {
        assert_eq!(
            accepted("SELECT * WHERE { ?s ?p ?o.OPT|IONAL {} }", "OPTIONAL"),
            "SELECT * WHERE { ?s ?p ?o.OPTIONAL {} }"
        );
        // `ex:foo\/Per` is typed, which no term matches; a scan that stops
        // at the `/` would read `Per`.
        let text = "PREFIX ex: <http://e/>\nSELECT * WHERE { ?s a ex:foo\\/Per|son }";
        assert_eq!(offered(text), Vec::<String>::new());
    }

    /// An IRI not closed yet takes no name: after a `<` that is no
    /// comparison. A `<` after an operand in an expression is less-than.
    #[test]
    fn nothing_is_offered_in_an_unclosed_iri() {
        for text in [
            "SELECT * WHERE { ?s a <Per|",
            "SELECT * WHERE { ?s a <|",
            "SELECT * WHERE { ?s a <<<Per|",
            "SELECT * WHERE { ?s a <foo~bar|",
            "SELECT * WHERE { ?s a <doc?x|",
            "SELECT * WHERE { ?s ?p ?o FILTER(?o = <STR|) }",
            "SELECT * WHERE { BIND(<foa| AS ?x) }",
            // In a triple term, `<` opens an IRI.
            "SELECT * WHERE { ?t ?p ?o FILTER(?t = <<( ?s ?p <ex:Per| )>>) }",
        ] {
            assert_eq!(offered(text), Vec::<String>::new(), "{text}");
        }
        for (text, want) in [
            ("SELECT * WHERE { ?s ?p ?o FILTER(?o <STRL| ) }", "STRLEN"),
            // In a subquery's projection and modifiers.
            (
                "SELECT * WHERE { { SELECT ?price (?o <?pr| AS ?x) WHERE { ?s ?p ?o } } }",
                "?price",
            ),
            (
                "SELECT * WHERE { { SELECT ?o WHERE { ?s ?p ?o } ORDER BY ASC(?o <?|) } }",
                "?o",
            ),
            // After a triple term.
            (
                "SELECT * WHERE { ?s ?p ?o FILTER(<<( ?s ?p ?o )>> <STRL| ) }",
                "STRLEN",
            ),
        ] {
            let less = offered(text);
            assert!(less.iter().any(|l| l == want), "{text}: {less:?}");
        }
        // A comparison `<` blocks nothing: the same items as without it.
        let modifier =
            "SELECT * WHERE { { SELECT ?o WHERE { ?s ?p ?o } ORDER BY ASC(?o <STRL|) } }";
        has(&offered(modifier), &["STRLEN"]);
        assert_eq!(offered(modifier), offered(&modifier.replace(" <", " ")));
    }

    /// A bare `_:` is a blank node being typed: no name is offered for it.
    #[test]
    fn nothing_is_offered_for_a_bare_blank_node_prefix() {
        assert_eq!(offered("SELECT * WHERE { ?s a _:| }"), Vec::<String>::new());
    }

    /// The whole local name is replaced, past a dot inside it.
    #[test]
    fn a_completion_replaces_the_whole_local_name() {
        assert_eq!(
            accepted(
                "PREFIX ex: <http://e/>\nSELECT * WHERE { ?s a ex:Per|.son }",
                "ex:Person"
            ),
            "PREFIX ex: <http://e/>\nSELECT * WHERE { ?s a ex:Person }"
        );
    }

    #[test]
    fn an_added_prefix_ends_its_line_like_the_file() {
        let items = items("PREFIX a: <http://a/>\rSELECT * WHERE { ?s foaf:na| }\r");
        let edit = items
            .iter()
            .find_map(|i| i.additional_text_edits.as_ref())
            .map(|e| e[0].new_text.clone());
        assert_eq!(
            edit.as_deref(),
            Some("PREFIX foaf: <http://xmlns.com/foaf/0.1/>\r")
        );
    }

    fn has(got: &[String], want: &[&str]) {
        for w in want {
            assert!(got.iter().any(|g| g == w), "{w} not in {got:?}");
        }
    }

    fn lacks(got: &[String], unwanted: &[&str]) {
        for w in unwanted {
            assert!(!got.iter().any(|g| g == w), "{w} in {got:?}");
        }
    }

    const EX: &str = "PREFIX ex: <http://e/>\n";

    #[test]
    fn update_keywords() {
        has(&offered(&format!("{EX}INSERT |")), &["DATA"]);
        let after = offered(&format!("{EX}INSERT DATA {{ ex:a ex:b ex:c }} ;\n|"));
        // A prologue may come before each operation.
        has(&after, &["INSERT DATA", "DELETE", "LOAD", "PREFIX"]);
        lacks(&after, &["SELECT"]);
        has(
            &offered(&format!("{EX}DELETE {{ ?s ex:p ?o }} |")),
            &["INSERT", "WHERE"],
        );
    }

    #[test]
    fn pattern_keywords_after_nested_groups_and_filters() {
        for text in [
            "SELECT * WHERE { ?s ex:p ?o OPTIONAL { ?s ex:q ?x } | }",
            "SELECT * WHERE { ?s ex:p ?o FILTER (?o > 1) | }",
            "SELECT * WHERE { ?s ex:p \"x\" . | }",
        ] {
            has(&offered(&format!("{EX}{text}")), &["OPTIONAL", "BIND"]);
        }
        // A subquery can start a group.
        has(&offered(&format!("{EX}SELECT * WHERE {{ |")), &["SELECT"]);
    }

    /// Story 37: after a path operator, and inside a path's brackets, a
    /// predicate: `a`, the properties first, no pattern keyword. `§` is
    /// the cursor (`|` is the operator).
    #[test]
    fn a_path_position_is_a_predicate() {
        let mut wrong = Vec::new();
        for path in [
            "ex:worksFor/§",
            "ex:worksFor/ex:§",
            "ex:worksFor|§",
            "^§",
            "!§",
            "!(ex:name|§)",
            "(ex:worksFor/§) ?o",
            "(§",
        ] {
            let text = format!("{EX}SELECT * WHERE {{ ?s a ex:Person . ?s {path} }}");
            let got: Vec<String> = items_at(&text, "§").into_iter().map(|i| i.label).collect();
            let first_term = got.iter().find(|l| l.starts_with("ex:") && l.len() > 3);
            let ok = (path.ends_with("ex:§") || got.iter().any(|l| l == "a"))
                && first_term.is_some_and(|l| l == "ex:worksFor" || l == "ex:name")
                && !got.iter().any(|l| l == "OPTIONAL" || l == "FILTER");
            if !ok {
                wrong.push(format!("{path}: {:?}", &got[..got.len().min(12)]));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Story 38: pattern keywords where a pattern can start, and not in a
    /// collection, in a triple term or after `GRAPH`.
    #[test]
    fn pattern_keywords_only_where_a_pattern_starts() {
        for text in [
            "SELECT * WHERE { ?s ex:worksFor ( | ) }",
            "SELECT * WHERE { ?s ex:worksFor <<( | )>> }",
            "SELECT * WHERE { GRAPH | }",
            "SELECT * WHERE { SERVICE | }",
        ] {
            lacks(&offered(&format!("{EX}{text}")), &["OPTIONAL", "FILTER"]);
        }
        for text in [
            "SELECT * WHERE { | }",
            "SELECT * WHERE { ?s ex:p ?o . | }",
            "SELECT * WHERE { { ?s ex:p ?o } | }",
            "SELECT * WHERE { ?s ex:p ?o FILTER(?o > 1) | }",
            "SELECT * WHERE { ?s ex:p ?o | }",
            "SELECT * WHERE { ?s ex:p [ ex:q ?o ] | }",
            "SELECT * WHERE { ?s ex:p ( 1 2 ) | }",
            "SELECT * WHERE { ?s ex:p <<( ?a ex:q ?b )>> | }",
            "SELECT * WHERE { ?s ex:p ?o {¦ ex:q ?r ¦} | }",
        ] {
            let text = text.replace('¦', "|");
            let marked = format!("{EX}{text}").replacen(" | }", " § }", 1);
            let got: Vec<String> = items_at(&marked, "§")
                .into_iter()
                .map(|i| i.label)
                .collect();
            has(&got, &["OPTIONAL", "FILTER"]);
        }
    }

    #[test]
    fn values_rows_and_expressions() {
        has(
            &offered(&format!("{EX}SELECT * WHERE {{ VALUES ?x {{ | }} }}")),
            &["UNDEF"],
        );
        let filter = offered(&format!("{EX}SELECT * WHERE {{ ?s ex:p ?o FILTER(| }}"));
        has(&filter, &["STRLEN", "NOT EXISTS"]);
        lacks(&filter, &["COUNT", "OPTIONAL"]);
        has(
            &offered(&format!("{EX}SELECT * WHERE {{ ?s ex:p ?o }} ORDER BY |")),
            &["STR", "COUNT"],
        );
        has(
            &offered(&format!("{EX}SELECT * WHERE {{ ?s ex:p ?o }} HAVING (c|")),
            &["COUNT", "CONCAT"],
        );
    }

    /// A subquery's projection and modifiers complete as a query's do,
    /// whatever group holds it.
    #[test]
    fn a_subquery_completes_like_a_query() {
        for open in ["{", "OPTIONAL {", "MINUS {", "GRAPH ?g {"] {
            let sub =
                |rest: &str| format!("{EX}SELECT * WHERE {{ ?s ex:p ?o {open} SELECT {rest} }} }}");
            let where_ = "?o WHERE { ?s ex:p ?o }";
            for (text, want) in [
                (sub("(COU| AS ?n) WHERE { ?s ex:p ?o }"), "COUNT"),
                (sub(&format!("{where_} GROUP BY (STRL|)")), "STRLEN"),
                (sub(&format!("{where_} GROUP BY ?o HAVING (COU|)")), "COUNT"),
                (sub(&format!("{where_} ORDER BY ASC(?o <STRL|)")), "STRLEN"),
                (sub(&format!("{where_} ORDER BY DESC(COU|)")), "COUNT"),
                (sub(&format!("{where_} |")), "ORDER BY"),
                (sub("?o |"), "WHERE"),
                (sub("|"), "DISTINCT"),
                (sub("|"), "REDUCED"),
            ] {
                let got = offered(&text);
                has(&got, &[want]);
                lacks(&got, &["OPTIONAL"]);
            }
            // Its pattern is a group, its filter no place for an aggregate.
            let filter = offered(&sub("?o WHERE { ?s ex:p ?o FILTER(|) }"));
            has(&filter, &["STRLEN"]);
            lacks(&filter, &["COUNT"]);
            has(&offered(&sub("?o WHERE { ?s ex:p ?o . | }")), &["OPTIONAL"]);
        }
        // After the subquery, its group is a pattern again.
        has(
            &offered(&format!(
                "{EX}SELECT * WHERE {{ {{ SELECT ?o WHERE {{ ?s ex:p ?o }} }} | }}"
            )),
            &["OPTIONAL"],
        );
    }

    /// Between two `PREFIX ex:` lines, `ex:` completes with the first: the
    /// one in scope there.
    #[test]
    fn prefixed_names_complete_with_the_prefix_line_in_scope() {
        let got = offered(
            "PREFIX ex: <http://e/>\nINSERT DATA { ex:acme ex:| } ;\n\
             PREFIX ex: <http://other/>\nINSERT DATA { ex:a ex:b ex:c }\n",
        );
        assert!(got.iter().any(|l| l == "ex:worksFor"), "{got:?}");
    }

    #[test]
    fn slots_follow_the_triple() {
        // After `a ex:Person ,` classes still come first.
        let classes = offered(&format!("{EX}SELECT * WHERE {{ ?s a ex:Person , ex:| }}"));
        assert!(
            classes[0] == "ex:Org" || classes[0] == "ex:Person",
            "{classes:?}"
        );
        // After the predicate, an object: instances of the range first.
        let objects = offered(&format!(
            "{EX}SELECT * WHERE {{ ?s a ex:Person ; ex:worksFor ex:| }}"
        ));
        let mut first_two = objects[..2].to_vec();
        first_two.sort();
        assert_eq!(first_two, ["ex:acme", "ex:zed"], "{objects:?}");
        // After the subject, a predicate: the subject's class's properties.
        let preds = offered(&format!(
            "{EX}SELECT * WHERE {{ ?s a ex:Person . ?t ex:p ?o . ?s ex:| }}"
        ));
        assert_eq!(preds[0], "ex:worksFor", "{preds:?}");
        // Not for another subject.
        let other = offered(&format!(
            "{EX}SELECT * WHERE {{ ?s a ex:Person . ?t ex:| }}"
        ));
        assert_eq!(other[0], "ex:name", "{other:?}");
    }

    #[test]
    fn variables_keep_their_sigil_and_skip_the_one_typed() {
        let got = offered(&format!(
            "{EX}SELECT * WHERE {{ ?person ex:p $name . FILTER(?na| }}"
        ));
        has(&got, &["?name"]);
        lacks(&got, &["?na", "?person"]);
    }

    /// Story 34: each keyword of two words the module offers, accepted
    /// before its own second word, writes its first word only.
    #[test]
    fn a_multiword_keyword_before_its_second_word_writes_its_first() {
        let words: Vec<&str> = [UPDATE_FORMS, MODIFIERS, EXPRESSION]
            .concat()
            .into_iter()
            .filter(|w| w.contains(' '))
            .collect();
        assert_eq!(words.len(), 7, "{words:?}");
        let mut wrong = Vec::new();
        for word in words {
            let (first, second) = word.split_once(' ').unwrap();
            let typed = &first[..first.len() - 1];
            let (before, after) = match second {
                "BY" => ("SELECT ?s WHERE { ?s ?p ?o } ", format!(" {second} ?s")),
                "DATA" => ("", format!(" {second} {{ <urn:a> <urn:b> <urn:c> }}")),
                "WHERE" => ("", format!(" {second} {{ ?s ?p ?o }}")),
                "EXISTS" => (
                    "SELECT * WHERE { ?s ?p ?o FILTER(",
                    format!(" {second} {{ ?s ?p ?o }}) }}"),
                ),
                "IN" => (
                    "SELECT * WHERE { ?s ?p ?o FILTER(?o ",
                    format!(" {second} (<urn:a>)) }}"),
                ),
                other => panic!("no case for {other}"),
            };
            let marked = format!("{before}{typed}|{after}");
            let want = format!("{before}{first}{after}");
            let got = accepted(&marked, word);
            let doc = crate::sparql::Document::parse(&got, &PrefixMap::default(), None);
            if got != want || doc.has_errors() {
                wrong.push(format!("{word}: {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // A comment and a line break between the two words stay.
        let marked = "SELECT ?s WHERE { ?s ?p ?o } ORD| # by\n BY ?s";
        assert_eq!(
            accepted(marked, "ORDER BY"),
            "SELECT ?s WHERE { ?s ?p ?o } ORDER # by\n BY ?s"
        );
        // Before another word, both words.
        let marked = "SELECT ?s WHERE { ?s ?p ?o } ORD| LIMIT 1";
        assert_eq!(
            accepted(marked, "ORDER BY"),
            "SELECT ?s WHERE { ?s ?p ?o } ORDER BY LIMIT 1"
        );
    }

    /// Story 35: on the label of a `PREFIX` line, prefix names; no term,
    /// and no second declaration.
    #[test]
    fn a_prefix_label_offers_names_and_no_declaration() {
        for marked in [
            "PREFIX foa|: <http://xmlns.com/foaf/0.1/>\nSELECT * WHERE { ?s foaf:name ?o }",
            "PREFIX foaf:| <http://example.org/>\nSELECT * WHERE { ?s foaf:name ?o }",
        ] {
            let items = items(marked);
            let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
            assert!(labels.contains(&"foaf:"), "{marked:?}: {labels:?}");
            for i in &items {
                assert!(i.additional_text_edits.is_none(), "{marked:?}: {i:?}");
                assert!(i.label.ends_with(':'), "{marked:?}: {labels:?}");
            }
        }
    }

    /// Story 36: `$` after an IRI starts a variable; so does `?`, but where
    /// it is the path modifier of a predicate with its object after it.
    #[test]
    fn a_variable_is_offered_after_an_adjacent_iri() {
        has(&offered("SELECT ?price WHERE { <urn:s>$| }"), &["$price"]);
        has(&offered("SELECT ?price WHERE { <urn:s>?| }"), &["?price"]);
        has(
            &offered("SELECT ?price WHERE { <urn:s> <urn:p>?| }"),
            &["?price"],
        );
        has(
            &offered("SELECT ?price WHERE { <urn:s> <urn:p>$| }"),
            &["$price"],
        );
        lacks(
            &offered("SELECT ?price WHERE { <urn:s> <urn:p>?| <urn:o> }"),
            &["?price"],
        );
    }

    #[test]
    fn nothing_inside_strings_iris_or_comments() {
        for text in [
            "SELECT * WHERE { ?s ex:p \"ex:|\" }",
            "SELECT * WHERE { ?s ex:p \"ex:| }",
            "SELECT * WHERE { ?s ex:p <http://e/|> }",
            "# SEL|\nSELECT * {}",
        ] {
            assert!(offered(&format!("{EX}{text}")).is_empty(), "{text}");
        }
    }

    /// Every display feature at every offset of broken, multi-byte texts.
    #[test]
    fn never_panics_anywhere() {
        let texts = [
            "PREFIX é: <http://é/>\nSELECT ?ü (COUNT(?ü AS ?n) WHERE { ?ü a é:Ä ; é:p \"ö\"@de , <http://x/ü . OPTIONAL { ?ü é:",
            "INSERT DATA { <<( é:a é:b é:c )>> é:p [ é:q ( 1 2 ] } ; DELETE WHERE { ?s ?p ?o } ;; LOAD",
            "# ü\n$x ?? $ ? { } ) ( FILTER(( BIND(é:f(?x) AS ?y) } VALUES (?a { (1 UNDEF) } GROUP BY",
            "SELECT * {{{{ ?s ?p ?o }}}}} ORDER BY DESC(?s) LIMIT 1 OFFSET \"",
        ];
        let k = Knowledge::default();
        for text in texts {
            let q =
                SparqlAnalysis::new("file:///q.rq".into(), text, Arc::new(PrefixMap::default()));
            for enc in [Encoding::Utf8, Encoding::Utf16] {
                let end = q.position(enc, text.len() as u32);
                let all = Range::new(Position::new(0, 0), end);
                let _ = super::super::semantic_tokens_full(&q, &k, enc);
                let _ = super::super::semantic_tokens_range(&q, &k, enc, all);
                let _ =
                    super::super::inlay_hints(&q, &k, enc, all, crate::settings::InlayLabels::All);
                let _ = super::super::document_symbols(&q, enc);
                let _ = super::super::folding_ranges(&q);
                for (o, _) in text.char_indices().chain([(text.len(), ' ')]) {
                    let pos = q.position(enc, o as u32);
                    let _ = super::super::hover(&q, &k, enc, pos);
                    let params = CompletionParams {
                        text_document_position: TextDocumentPositionParams {
                            text_document: TextDocumentIdentifier {
                                uri: "file:///q.rq".parse().unwrap(),
                            },
                            position: pos,
                        },
                        work_done_progress_params: Default::default(),
                        partial_result_params: Default::default(),
                        context: None,
                    };
                    let _ = completion(&q, &k, enc, &params);
                }
            }
        }
    }

    /// Completion listed every matching term of the workspace (40,000, a
    /// label each) to keep 200, and ranked them after. It ranks first and
    /// builds labels for the terms kept: at most [`rdf::LIMIT`] + 1 per list.
    #[test]
    fn labels_are_built_only_for_the_terms_kept() {
        let k = crate::features::completion::tests::knowledge_of_widgets(40_000);
        for typed in ["{ ex:p| }", "{ ?s ex:p| }", "{ ?s ex:p1 p| }", "{ p| }"] {
            let marked = format!("PREFIX ex: <http://example.org/>\nSELECT * WHERE {typed}\n");
            let at = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let q =
                SparqlAnalysis::new("file:///q.rq".into(), &text, Arc::new(PrefixMap::default()));
            let pos = q.position(Encoding::Utf16, at as u32);
            let before = rdf::labels_built();
            let Some(CompletionResponse::List(list)) = completion_at(&q, &k, Encoding::Utf16, pos)
            else {
                panic!("a list")
            };
            let labels = rdf::labels_built() - before;
            assert!(labels <= rdf::LIMIT + 1, "{typed}: {labels} labels");
            assert_eq!(list.items.len(), rdf::LIMIT, "{typed}");
        }
    }

    /// A property far down a long list, moved up by its `rdfs:domain`,
    /// comes first.
    #[test]
    fn a_long_list_keeps_what_the_ranking_moves_up() {
        use crate::analysis::Analysis;
        let mut k = crate::features::completion::tests::knowledge_of_widgets(40_000);
        let domain = "@prefix ex: <http://example.org/> .\n\
            @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
            ex:p39999 rdfs:domain ex:Widget .\n";
        let a = Analysis::new("file:///w/domain.ttl".into(), domain, Arc::default(), true);
        k.set("file:///w/domain.ttl", Source::Disk, Arc::new(a));
        let marked =
            "PREFIX ex: <http://example.org/>\nSELECT * WHERE { ?s a ex:Widget . ?s ex:p| }\n";
        let at = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let q = SparqlAnalysis::new("file:///q.rq".into(), &text, Arc::new(PrefixMap::default()));
        let pos = q.position(Encoding::Utf16, at as u32);
        let Some(CompletionResponse::List(list)) = completion_at(&q, &k, Encoding::Utf16, pos)
        else {
            panic!("a list")
        };
        assert_eq!(list.items[0].label, "ex:p39999");
        assert_eq!(list.items.len(), rdf::LIMIT);
    }
}
