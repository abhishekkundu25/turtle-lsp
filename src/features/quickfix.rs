//! Quick fixes for the diagnostics of [`super::diagnostics`], and the
//! contract between the two: the [`FixData`] a diagnostic carries in its
//! `data`, written and read in this module only.
//!
//! [`Fixer::for_diagnostic`] gives the fixes of one diagnostic and costs the
//! same however many diagnostics the file has; [`Fixer::add_all_missing`] is
//! the one file-wide action. [`code_actions`] answers `textDocument/codeAction`
//! with both.

use super::diagnostics::{self, Found, SOURCE};
use super::prefixes::{declaration_edit, declaration_keyword, declarations_edit};
use crate::analysis::{Analysis, Encoding};
use crate::features::curation::{self, LABEL_WHITESPACE};
use crate::features::refactor::{keeps_kind, text_edits_in};
use crate::jsonld;
use crate::jsonld::context_edit::Tokens;
use crate::knowledge::Knowledge;
use crate::syntax::lexer::{After, Kind, Token};
use crate::syntax::names::newline;
use crate::syntax::{Family, Iri, Node, Severity, Span, Syntax, lines};
use crate::vocab::VOCABS;
use crate::workspace::{PREFIX_FILE, file_uri_name};
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;
use serde_json::Value;
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};

/// A namespace to bind an undeclared prefix name to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PrefixCandidate {
    pub(crate) namespace: String,
    /// Workspace files that bind the name to it (0 for a well-known one the
    /// project does not use).
    pub(crate) files: u32,
}

/// What a diagnostic tells the quick fix for it, kept in `Diagnostic.data`.
/// The JSON shape of each variant is the wire contract with the clients,
/// which send the diagnostics back with `textDocument/codeAction`; the code
/// of the diagnostic tells which variant it is ([`FixData::of`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(crate) enum FixData {
    /// `undeclared-prefix`: the namespaces `prefix` could be bound to, best
    /// first (`namespace` repeats the first).
    UndeclaredPrefix {
        prefix: String,
        namespace: String,
        candidates: Vec<PrefixCandidate>,
    },
    /// `jsonld-undefined-prefix`: `prefix` is not in the `@context`, and the
    /// workspace knows `namespace` for it.
    UndefinedPrefix { prefix: String, namespace: String },
    /// `unknown-term`, `undescribed-term` and `label-whitespace`: the text
    /// that replaces the diagnostic's range, and the text that was there
    /// when the diagnostic was made. Where other text stands now, no fix.
    Replace { replace: String, was: String },
    /// `unresolved-import`: whether the Fetch command can load the import,
    /// whose IRI may name no web address (a catalog maps it to one), or a
    /// web address that a catalog maps to a file.
    Fetch { fetch: bool },
}

impl FixData {
    /// The `data` of a diagnostic.
    pub(crate) fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("fix data serialises")
    }

    /// Set `d.data` to this.
    pub(crate) fn attach(&self, d: &mut Diagnostic) {
        d.data = Some(self.to_value());
    }

    /// The fix data of `d`, if it is a diagnostic of ours that carries some.
    pub(crate) fn of(d: &Diagnostic) -> Option<FixData> {
        if d.source.as_deref() != Some(SOURCE) {
            return None;
        }
        let Some(NumberOrString::String(code)) = &d.code else {
            return None;
        };
        let data = d.data.as_ref()?;
        let text = |key: &str| data[key].as_str().map(str::to_string);
        match code.as_str() {
            "undeclared-prefix" => {
                // Older diagnostics carry one namespace and no candidate list.
                let candidates: Vec<PrefixCandidate> = match &data["candidates"] {
                    Value::Array(list) => list
                        .iter()
                        .filter_map(|c| {
                            Some(PrefixCandidate {
                                namespace: c["namespace"].as_str()?.to_string(),
                                files: c["files"].as_u64().unwrap_or(0) as u32,
                            })
                        })
                        .collect(),
                    _ => text("namespace")
                        .map(|namespace| PrefixCandidate {
                            namespace,
                            files: 0,
                        })
                        .into_iter()
                        .collect(),
                };
                Some(FixData::UndeclaredPrefix {
                    prefix: text("prefix")?,
                    namespace: text("namespace")
                        .or_else(|| candidates.first().map(|c| c.namespace.clone()))
                        .unwrap_or_default(),
                    candidates,
                })
            }
            jsonld::lint::UNDEFINED_PREFIX => Some(FixData::UndefinedPrefix {
                prefix: text("prefix")?,
                namespace: text("namespace")?,
            }),
            "unknown-term" | crate::features::lint::CODE | LABEL_WHITESPACE => {
                Some(FixData::Replace {
                    replace: text("replace")?,
                    was: text("was")?,
                })
            }
            crate::imports::UNRESOLVED => data["fetch"]
                .as_bool()
                .map(|fetch| FixData::Fetch { fetch }),
            _ => None,
        }
    }

    /// The prefix this fix declares: fixes of one prefix are offered once.
    pub(crate) fn prefix(&self) -> Option<&str> {
        match self {
            FixData::UndeclaredPrefix { prefix, .. } | FixData::UndefinedPrefix { prefix, .. } => {
                Some(prefix)
            }
            FixData::Replace { .. } | FixData::Fetch { .. } => None,
        }
    }
}

/// Namespaces for prefix `name`, best first: the project's most common
/// binding, then the well-known vocabulary's if different.
pub(crate) fn prefix_candidates(name: &str, k: &Knowledge) -> Vec<PrefixCandidate> {
    // The empty prefix is file-local by convention: no project binding for it.
    let project = if name.is_empty() {
        vec![]
    } else {
        k.bindings(name)
    };
    let mut out: Vec<PrefixCandidate> = project
        .into_iter()
        .take(1)
        .map(|(ns, files)| PrefixCandidate {
            namespace: ns.to_string(),
            files,
        })
        .collect();
    if let Some(v) = VOCABS.by_prefix(name)
        && !out.iter().any(|c| c.namespace == v.namespace)
    {
        out.push(PrefixCandidate {
            namespace: v.namespace.to_string(),
            files: 0,
        });
    }
    out
}

/// Completes an `undeclared-prefix` diagnostic for prefix `name`: names the
/// best namespace in the message as a declaration in the document's syntax
/// (`keyword` is `@prefix` or `PREFIX`), and keeps every candidate in its
/// [`FixData`] for the quick fixes; or says where to declare it when nothing
/// is known.
pub(crate) fn add_prefix_note(
    d: &mut Diagnostic,
    name: &str,
    cands: &[PrefixCandidate],
    keyword: &str,
) {
    let Some(first) = cands.first() else {
        d.message
            .push_str(". Declare it, or add it to a prefixes.ttl in the project");
        return;
    };
    d.message
        .push_str(&format!(" (add {keyword} {name}: <{}>)", first.namespace));
    FixData::UndeclaredPrefix {
        prefix: name.to_string(),
        namespace: first.namespace.clone(),
        candidates: cands.to_vec(),
    }
    .attach(d);
}

/// The title of the quick fix that adds candidate `c` for `prefix`, with
/// `keyword` `@prefix` or `PREFIX`.
pub(crate) fn candidate_title(prefix: &str, c: &PrefixCandidate, keyword: &str) -> String {
    let mut title = format!("Add {keyword} {prefix}: <{}>", c.namespace);
    match c.files {
        0 => {}
        1 => title.push_str(" (used in 1 file)"),
        n => title.push_str(&format!(" (used in {n} files)")),
    }
    title
}

/// What removing the directive at `span` deletes: its whole line(s) when it
/// is alone on them, else just the directive.
pub(crate) fn removal(text: &str, span: Span) -> Span {
    let (start, end) = (span.start as usize, span.end as usize);
    let line_start = lines::line_start(text, start);
    // Past the line's break: a `\r\n` is one.
    let line_end = lines::line_end(text, end);
    let line_end = match &text.as_bytes()[line_end..] {
        [b'\r', b'\n', ..] => line_end + 2,
        [_, ..] => line_end + 1,
        [] => line_end,
    };
    let alone = text[line_start..start].trim().is_empty() && text[end..line_end].trim().is_empty();
    if alone {
        Span::new(line_start as u32, line_end as u32)
    } else {
        span
    }
}

/// Whether the next text from `at`, past white space and comments, is an
/// `@` word or a string: the tokens whose reading depends on the tokens
/// before them (a string after `VERSION` takes no language tag).
fn at_word_next(text: &str, at: usize) -> bool {
    let b = text.as_bytes();
    let mut i = at;
    while let Some(&c) = b.get(i) {
        match c {
            b'#' => i = lines::line_end(text, i),
            c if c.is_ascii_whitespace() => i += 1,
            c => return matches!(c, b'@' | b'"' | b'\''),
        }
    }
    false
}

/// Whether the last token before `at` is surely neither a string nor
/// `VERSION`, from its line alone: a line with no quote, no `#` outside
/// `<…>` (so not in a comment) and no word `version`. Short of that, ask
/// the tokens.
fn no_string_before(text: &str, at: usize) -> bool {
    let before = text[..at].trim_end();
    let line = &before[lines::line_start(before, before.len())..];
    if line.to_ascii_lowercase().contains("version") {
        return false;
    }
    let mut iri = false;
    for c in line.bytes() {
        match c {
            b'"' | b'\'' => return false,
            b'#' if !iri => return false,
            b'<' => iri = true,
            b'>' => iri = false,
            _ => {}
        }
    }
    true
}

/// Whether the text after `span` reads as it did once `span` is removed:
/// what comes before it and what it ends with leave the lexer in one state.
/// After a string (a statement with no dot), `@prefix` is its language tag:
/// a directive between them is all that keeps the next one a directive.
fn reads_alike(toks: &[Token], span: Span) -> bool {
    let (before, to) = (
        toks.partition_point(|t| t.end <= span.start),
        toks.partition_point(|t| t.start < span.end),
    );
    After::default().after(toks[..before].iter()) == After::default().after(toks[..to].iter())
}

/// The quick fixes of one RDF document. What it works out about the document
/// (its ontology, the imports a namespace could come from) it keeps, so the
/// fixes of thousands of diagnostics cost no more than one each.
pub(crate) struct Fixer<'a> {
    a: &'a Analysis,
    k: &'a Knowledge,
    enc: Encoding,
    uri: &'a Uri,
    /// The document's ontology and its first statement ending in '.'.
    ontology: OnceCell<Option<(Iri, Span)>>,
    /// [`Fixer::import_insertion`] by namespace.
    imports: RefCell<FxHashMap<String, Option<(String, TextEdit)>>>,
    /// Where each undeclared prefix is first used.
    first_uses: OnceCell<FxHashMap<&'a str, u32>>,
    /// [`Fixer::undefined_at`]: the uses of undefined prefixes now.
    undefined: OnceCell<FxHashMap<Span, &'a str>>,
    /// [`Fixer::declaration`] by prefix, namespace and the offset it serves.
    declarations: RefCell<FxHashMap<(String, String, u32), TextEdit>>,
    /// The document's tokens, lexed once for all the fixes when it keeps none.
    tokens: OnceCell<Cow<'a, [Token]>>,
    /// [`Fixer::flagged`]: the declarations the prefix checks flag now.
    flagged: OnceCell<Flagged>,
    /// The JSON-LD document's tokens, where a `@context` member is added.
    json: OnceCell<Tokens<'a>>,
    /// [`Fixer::replaceable`]: the replacements `unknown-term`,
    /// `undescribed-term` and `label-whitespace` propose now.
    replacements: [OnceCell<FxHashSet<(Span, String)>>; 3],
}

/// The spans of the prefix declarations the diagnostics flag in the document
/// as it is now: a client's prefix diagnostic is fixed only at one of these.
#[derive(Default)]
struct Flagged {
    unused: FxHashSet<Span>,
    duplicate: FxHashSet<Span>,
}

impl<'a> Fixer<'a> {
    /// A fixer for `a`, whose edits go to `uri`.
    pub(crate) fn new(a: &'a Analysis, k: &'a Knowledge, enc: Encoding, uri: &'a Uri) -> Fixer<'a> {
        Fixer {
            a,
            k,
            enc,
            uri,
            ontology: OnceCell::new(),
            imports: RefCell::default(),
            first_uses: OnceCell::new(),
            undefined: OnceCell::new(),
            declarations: RefCell::default(),
            tokens: OnceCell::new(),
            flagged: OnceCell::new(),
            json: OnceCell::new(),
            replacements: Default::default(),
        }
    }

    /// The span `r` names in the document as it is now; `None` when an end
    /// does not convert exactly ([`Analysis::exact_offset`]): the client's
    /// range was made for another text.
    fn span(&self, r: Range) -> Option<Span> {
        let start = self.a.exact_offset(self.enc, r.start)?;
        let end = self.a.exact_offset(self.enc, r.end)?;
        (start <= end).then(|| Span::new(start, end))
    }

    /// Whether the document as it is now has a finding of `code` at `span`
    /// whose fix writes `replace`: a client's diagnostic is fixed only
    /// where one is. One made for an older text can name the same bytes
    /// where they are no label any more, or a name another prefix binding
    /// gives another IRI. The findings of a code are made once, by the
    /// check that reports them.
    fn replaceable(&self, code: &str, span: Span, replace: &str) -> bool {
        let (a, k) = (self.a, self.k);
        let of = |found: &Found| match FixData::of(&found.diagnostic) {
            Some(FixData::Replace { replace, .. }) => Some((found.span, replace)),
            _ => None,
        };
        let live = match code {
            "unknown-term" => self.replacements[0].get_or_init(|| {
                diagnostics::term_findings(a, k)
                    .0
                    .iter()
                    .filter_map(of)
                    .collect()
            }),
            crate::features::lint::CODE => self.replacements[1].get_or_init(|| {
                let found = crate::features::lint::undescribed_terms(a, k, self.enc);
                let mut found: Vec<Found> = found
                    .into_iter()
                    .filter_map(|diagnostic| {
                        let span = self.span(diagnostic.range)?;
                        Some(Found { span, diagnostic })
                    })
                    .collect();
                // Here, not in the diagnostics: it reads the whole JSON.
                if a.parsed.syntax.family() == Family::JsonLd {
                    let found = found.iter_mut().map(|f| (f.span, &mut f.diagnostic));
                    diagnostics::no_colliding_keys(a, found);
                }
                found.iter().filter_map(of).collect()
            }),
            _ => self.replacements[2].get_or_init(|| {
                let found = curation::whitespace(a, 0..a.parsed.triples.len());
                found.iter().filter_map(|(_, f)| of(f)).collect()
            }),
        };
        live.contains(&(span, replace.to_string()))
    }

    /// The declarations `unused-prefix` and `duplicate-prefix` flag now, as
    /// [`super::diagnostics`] finds them: a prefixed name in a statement
    /// error recovery skipped still uses its prefix, and a prefixes.ttl
    /// leaves prefixes unused.
    fn flagged(&self) -> &Flagged {
        self.flagged.get_or_init(|| {
            let a = self.a;
            let mut flagged = Flagged::default();
            let mut seen: FxHashMap<&str, Iri> = FxHashMap::default();
            for p in &a.parsed.prefixes {
                if seen.insert(&p.name, p.iri) == Some(p.iri) {
                    flagged.duplicate.insert(p.span);
                }
            }
            if file_uri_name(&a.uri).as_deref() == Some(PREFIX_FILE) {
                return flagged;
            }
            let mut used: FxHashSet<&str> = a
                .parsed
                .prefix_uses
                .iter()
                .map(|u| u.name.as_str())
                .collect();
            if a.parsed
                .errors
                .iter()
                .any(|e| e.severity == Severity::Error)
            {
                let names: FxHashSet<u32> = a
                    .parsed
                    .prefixes
                    .iter()
                    .map(|p| p.name_span.start)
                    .collect();
                let tokens = self.tokens.get_or_init(|| a.tokens_or_lexed());
                used.extend(
                    tokens
                        .iter()
                        .filter(|t| t.kind == Kind::PName && !names.contains(&t.start))
                        .filter_map(|t| a.text[t.start as usize..t.end as usize].split(':').next()),
                );
            }
            flagged.unused = a
                .parsed
                .prefixes
                .iter()
                .filter(|p| !used.contains(p.name.as_str()))
                .map(|p| p.span)
                .collect();
            flagged
        })
    }

    /// Whether `span` is a use of `prefix` that the document does not define
    /// now, as [`super::diagnostics`] finds them: a client's
    /// `undeclared-prefix` or `jsonld-undefined-prefix` diagnostic is fixed
    /// only there. One made before the prefix was defined would define it a
    /// second time, bound to another namespace.
    fn undefined_at(&self, span: Span, prefix: &str) -> bool {
        let uses = self.undefined.get_or_init(|| {
            let a = self.a;
            if a.parsed.syntax.family() == Family::JsonLd {
                jsonld::lint::undefined_prefixes(&a.text, &a.source_index)
                    .into_iter()
                    .collect()
            } else {
                a.parsed
                    .prefix_uses
                    .iter()
                    .filter(|u| !u.resolved)
                    .map(|u| (u.span, u.name.as_str()))
                    .collect()
            }
        });
        uses.get(&span) == Some(&prefix)
    }

    /// Edits replacing whole tokens, through [`text_edits_in`].
    fn text_edits(&self, reps: Vec<(Span, String)>) -> Vec<TextEdit> {
        let tokens = self.tokens.get_or_init(|| self.a.tokens_or_lexed());
        text_edits_in(self.a, tokens, self.enc, reps)
    }

    /// The edit that declares `prefix` as `ns` for a use at `at`. Every use
    /// of one prefix gets the same edit (it goes before the prefix's first
    /// use), so it is worked out once, not once per use.
    fn declaration(&self, prefix: &str, ns: &str, at: u32) -> TextEdit {
        let first = self.first_uses.get_or_init(|| {
            let mut first: FxHashMap<&str, u32> = FxHashMap::default();
            for u in self.a.parsed.prefix_uses.iter().filter(|u| !u.resolved) {
                let at = first.entry(&u.name).or_insert(u.span.start);
                *at = (*at).min(u.span.start);
            }
            first
        });
        let before = first.get(prefix).map_or(at, |f| (*f).min(at));
        let key = (prefix.to_string(), ns.to_string(), before);
        if let Some(edit) = self.declarations.borrow().get(&key) {
            return edit.clone();
        }
        let edit = declaration_edit(self.a, self.enc, prefix, ns, before);
        self.declarations.borrow_mut().insert(key, edit.clone());
        edit
    }

    fn edit(&self, edits: Vec<TextEdit>) -> Option<WorkspaceEdit> {
        let mut changes = std::collections::HashMap::new();
        changes.insert(self.uri.clone(), edits);
        Some(WorkspaceEdit {
            changes: Some(changes),
            ..Default::default()
        })
    }

    /// The quick fix `title` for `d`; none when its edits would change what
    /// the file is read as ([`keeps_kind`]).
    fn quick(
        &self,
        title: String,
        d: &Diagnostic,
        edits: Vec<TextEdit>,
        preferred: bool,
    ) -> Option<CodeAction> {
        keeps_kind(self.a, self.enc, &edits).then(|| CodeAction {
            title,
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(vec![d.clone()]),
            edit: self.edit(edits),
            is_preferred: Some(preferred),
            ..Default::default()
        })
    }

    /// The quick fixes for `d` alone, preferred first among them as the
    /// diagnostic's kind lists them. Nothing here looks at the other
    /// diagnostics or at the file as a whole. None in a document that is
    /// not edited ([`super::writes`]: RDF/XML), whatever `d` says.
    pub(crate) fn for_diagnostic(&self, d: &Diagnostic) -> Vec<CodeAction> {
        if !super::writes(self.a.parsed.syntax) || d.source.as_deref() != Some(SOURCE) {
            return Vec::new();
        }
        let Some(NumberOrString::String(code)) = &d.code else {
            return Vec::new();
        };
        let (a, enc) = (self.a, self.enc);
        // A prefix diagnostic is fixed only in the syntax family it was
        // made for: one made before the text changed family would write
        // the other syntax.
        let jsonld = a.parsed.syntax.family() == Family::JsonLd;
        match code.as_str() {
            "undeclared-prefix" if !jsonld => {
                let Some(FixData::UndeclaredPrefix {
                    prefix, candidates, ..
                }) = FixData::of(d)
                else {
                    return Vec::new();
                };
                let Some(Span { start: at, .. }) = self
                    .span(d.range)
                    .filter(|&s| self.undefined_at(s, &prefix))
                else {
                    return Vec::new();
                };
                // The title names what the edit inserts.
                let keyword = declaration_keyword(a);
                let mut out = Vec::new();
                for (i, c) in candidates.iter().enumerate() {
                    let edit = self.declaration(&prefix, &c.namespace, at);
                    out.extend(self.quick(
                        candidate_title(&prefix, c, keyword),
                        d,
                        vec![edit],
                        i == 0,
                    ));
                }
                for c in &candidates {
                    let Some((onto, insert)) = self.import_insertion(&c.namespace) else {
                        continue;
                    };
                    let edit = self.declaration(&prefix, &c.namespace, at);
                    out.extend(self.quick(
                        format!("Add prefix '{prefix}:' and import <{onto}>"),
                        d,
                        vec![edit, insert],
                        false,
                    ));
                }
                out
            }
            jsonld::lint::UNDEFINED_PREFIX if jsonld => {
                let Some(FixData::UndefinedPrefix { prefix, namespace }) = FixData::of(d) else {
                    return Vec::new();
                };
                let Some(Span { start: offset, .. }) = self
                    .span(d.range)
                    .filter(|&s| self.undefined_at(s, &prefix))
                else {
                    return Vec::new();
                };
                let member = format!("{}: {}", Value::from(&*prefix), Value::from(namespace));
                let tokens = self.json.get_or_init(|| Tokens::new(&a.text));
                let (at, del, new_text) =
                    tokens.add_member_in(&a.source_index, offset as usize, &member);
                // First in an object with the key already, the member counts
                // for nothing (the last one does): the reader took another
                // context than the one the text shows.
                if new_text.starts_with(&member) && tokens.object_before_has(at, &prefix) {
                    return Vec::new();
                }
                let edit = TextEdit {
                    range: a.range(enc, Span::new(at as u32, (at + del) as u32)),
                    new_text,
                };
                Vec::from_iter(self.quick(
                    format!("Add {member} to the @context"),
                    d,
                    vec![edit],
                    true,
                ))
            }
            "unused-prefix" | "duplicate-prefix" => {
                let title = if code == "unused-prefix" {
                    "Remove unused prefix"
                } else {
                    "Remove duplicate prefix"
                };
                let flagged = if code == "unused-prefix" {
                    &self.flagged().unused
                } else {
                    &self.flagged().duplicate
                };
                let Some(span) = self.span(d.range).filter(|s| flagged.contains(s)) else {
                    return Vec::new();
                };
                let span = removal(&a.text, span);
                if at_word_next(&a.text, span.end as usize)
                    && !no_string_before(&a.text, span.start as usize)
                    && !reads_alike(self.tokens.get_or_init(|| a.tokens_or_lexed()), span)
                {
                    return Vec::new();
                }
                let edits = self.text_edits(vec![(span, String::new())]);
                Vec::from_iter(self.quick(title.to_string(), d, edits, true))
            }
            "unknown-term" | crate::features::lint::CODE => {
                let Some(FixData::Replace { replace, .. }) = FixData::of(d) else {
                    return Vec::new();
                };
                let live = |s: &Span| self.replaceable(code, *s, &replace);
                let Some(span) = self.span(d.range).filter(live) else {
                    return Vec::new();
                };
                let edits = self.text_edits(vec![(span, replace.clone())]);
                Vec::from_iter(self.quick(format!("Change to '{replace}'"), d, edits, true))
            }
            LABEL_WHITESPACE => {
                let Some(FixData::Replace { replace, .. }) = FixData::of(d) else {
                    return Vec::new();
                };
                let live = |s: &Span| self.replaceable(code, *s, &replace);
                let Some(span) = self.span(d.range).filter(live) else {
                    return Vec::new();
                };
                let edits = match a.parsed.syntax.family() {
                    Family::JsonLd => vec![TextEdit {
                        range: a.range(enc, span),
                        new_text: replace,
                    }],
                    Family::Turtle => self.text_edits(vec![(span, replace)]),
                    // The span is the triple's, not a string written there;
                    // no quick fix writes OWL Functional syntax or OWL/XML.
                    Family::ReadOnly => return Vec::new(),
                };
                Vec::from_iter(self.quick(
                    "Trim the label's whitespace".to_string(),
                    d,
                    edits,
                    true,
                ))
            }
            _ => Vec::new(),
        }
    }

    /// "Add all missing prefixes (n)" when the file has more than one
    /// undeclared prefix with a namespace to add; none for N-Triples and
    /// N-Quads, which have no prefixes to add, and none for JSON-LD, whose
    /// prefixes are its context's, and RDF/XML, OWL Functional syntax and
    /// OWL/XML, which are not edited. It reads
    /// the whole file, so it is made once per request, not once per
    /// diagnostic.
    pub(crate) fn add_all_missing(&self) -> Option<CodeAction> {
        let a = self.a;
        match a.parsed.syntax {
            Syntax::Turtle | Syntax::TriG => {}
            Syntax::NTriples
            | Syntax::NQuads
            | Syntax::JsonLd
            | Syntax::RdfXml
            | Syntax::OwlFunctional
            | Syntax::OwlXml => return None,
        }
        let mut all: Vec<(String, String)> = Vec::new();
        for u in a.parsed.prefix_uses.iter().filter(|u| !u.resolved) {
            if !all.iter().any(|(p, _)| *p == u.name)
                && let Some(c) = prefix_candidates(&u.name, self.k).into_iter().next()
            {
                all.push((u.name.to_string(), c.namespace));
            }
        }
        if all.len() < 2 {
            return None;
        }
        let decls: Vec<(&str, &str)> = all.iter().map(|(p, ns)| (&**p, &**ns)).collect();
        let edits = vec![declarations_edit(a, self.enc, &decls, u32::MAX)];
        Some(CodeAction {
            title: format!("Add all missing prefixes ({})", all.len()),
            kind: Some(CodeActionKind::QUICKFIX),
            edit: self.edit(edits),
            ..Default::default()
        })
    }

    /// For a namespace described by an ontology in the workspace or an import
    /// (never a well-known vocabulary), the edit that makes this document's
    /// ontology import it: `<subject> owl:imports <ontology> .` after the
    /// ontology's statement. `None` when the document is no ontology, already
    /// imports it, or is that ontology's own source.
    fn import_insertion(&self, ns: &str) -> Option<(String, TextEdit)> {
        if let Some(known) = self.imports.borrow().get(ns) {
            return known.clone();
        }
        let found = self.find_import_insertion(ns);
        self.imports
            .borrow_mut()
            .insert(ns.to_string(), found.clone());
        found
    }

    fn find_import_insertion(&self, ns: &str) -> Option<(String, TextEdit)> {
        let (a, k) = (self.a, self.k);
        if VOCABS.by_namespace(ns).is_some() {
            return None;
        }
        let (subject, stmt_span) = (*self.ontology.get_or_init(|| document_ontology(a)))
            .as_ref()
            .copied()?;
        let imports = Iri::get(crate::imports::OWL_IMPORTS);
        let imported = |o: Iri| {
            a.parsed
                .triples
                .iter()
                .any(|t| Some(t.p) == imports && t.s == Node::Iri(subject) && t.o == Node::Iri(o))
        };
        let (onto, _) = k
            .ontologies_describing(ns)
            .into_iter()
            .find(|(o, uri)| *uri != a.uri && *o != subject)?;
        if imported(onto) {
            return None;
        }
        let predicate = owl_pname(a, stmt_span.start)
            .map(|p| format!("{p}:imports"))
            .unwrap_or_else(|| format!("<{OWL}imports>"));
        let pos = a.position(self.enc, stmt_span.end);
        Some((
            onto.to_string(),
            TextEdit {
                range: Range::new(pos, pos),
                new_text: format!("{}<{subject}> {predicate} <{onto}> .", newline(&a.text)),
            },
        ))
    }
}

const OWL: &str = "http://www.w3.org/2002/07/owl#";

/// The document's ontology and the span of its first statement that ends
/// in '.'.
fn document_ontology(a: &Analysis) -> Option<(Iri, Span)> {
    let ontology = Iri::get(crate::knowledge::OWL_ONTOLOGY)?;
    a.parsed.statements.iter().find_map(|st| {
        let (s, _) = st.subject.as_ref()?;
        let typed = a.types.get(s).is_some_and(|t| t.contains(&ontology));
        let closed = a.text[..st.span.end as usize].ends_with('.');
        (typed && closed && st.span.end > st.span.start).then_some((*s, st.span))
    })
}

/// A prefix name bound to the OWL namespace at offset `at` (declared before
/// it in the document, else from the project's prefixes file).
fn owl_pname(a: &Analysis, at: u32) -> Option<String> {
    let mut bound: FxHashMap<&str, &str> = FxHashMap::default();
    for p in a.parsed.prefixes.iter().filter(|p| p.span.end <= at) {
        bound.insert(&p.name, &p.iri);
    }
    let mut names: Vec<&str> = bound
        .iter()
        .filter(|(_, iri)| **iri == OWL)
        .map(|(n, _)| *n)
        .collect();
    if names.is_empty() {
        names = a
            .external
            .iter()
            .filter(|(n, iri)| *iri == OWL && !bound.contains_key(n.as_str()))
            .map(|(n, _)| n.as_str())
            .collect();
    }
    names.sort_by_key(|n| (*n != "owl", *n));
    names.first().map(|n| n.to_string())
}

/// Quick fixes for the diagnostics of `params`, plus "add all missing
/// prefixes". A prefix several diagnostics miss is fixed once, at the first
/// that gets a fix. In JSON-LD it is missing in each context that lacks it:
/// once for each place its member goes to.
pub fn code_actions(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    params: &CodeActionParams,
) -> Vec<CodeActionOrCommand> {
    let fixer = Fixer::new(a, k, enc, &params.text_document.uri);
    let mut actions = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    // The members added to a `@context`: where, and the text.
    let mut members: FxHashSet<(Position, String)> = FxHashSet::default();
    for d in &params.context.diagnostics {
        let data = FixData::of(d);
        let prefix = data.as_ref().and_then(FixData::prefix);
        let member = matches!(data, Some(FixData::UndefinedPrefix { .. }));
        if !member && prefix.is_some_and(|p| missing.iter().any(|q| q == p)) {
            continue;
        }
        let mut fixes = fixer.for_diagnostic(d);
        if member {
            fixes.retain(|c| {
                let edits = c.edit.iter().flat_map(|e| e.changes.iter().flatten());
                let mut edits = edits.flat_map(|(_, edits)| edits);
                edits.all(|e| members.insert((e.range.start, e.new_text.clone())))
            });
        }
        if let Some(p) = prefix
            && !fixes.is_empty()
        {
            missing.push(p.to_string());
        }
        actions.extend(fixes.into_iter().map(CodeActionOrCommand::CodeAction));
    }
    actions.extend(fixer.add_all_missing().map(CodeActionOrCommand::CodeAction));
    // Of the kinds `context.only` asks for, as the other sources filter.
    let only = params.context.only.as_deref();
    actions.retain(|c| match c {
        CodeActionOrCommand::CodeAction(c) => c
            .kind
            .as_ref()
            .is_none_or(|k| super::refactor::wanted(only, k)),
        CodeActionOrCommand::Command(_) => true,
    });
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::diagnostics::diagnostics;
    use std::sync::Arc;

    /// The quick fixes offered for every diagnostic of `text`.
    fn fixes(uri: &str, text: &str) -> (Analysis, Vec<CodeAction>) {
        let a = Analysis::new(uri.into(), text, Arc::default(), true);
        let actions = fixes_of(&a);
        (a, actions)
    }

    /// The quick fixes offered for every diagnostic of `a`.
    fn fixes_of(a: &Analysis) -> Vec<CodeAction> {
        let k = Knowledge::default();
        let diagnostics = diagnostics(a, &k, Encoding::Utf8);
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: a.uri.parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics,
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        code_actions(a, &k, Encoding::Utf8, &params)
            .into_iter()
            .filter_map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => Some(c),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_filters_inside_the_quick_fix_source() {
        let text = "@prefix a: <http://a/> .\nfoaf:x a:p a:o .\n";
        let a = Analysis::new("file:///t/doc.ttl".into(), text, Arc::default(), true);
        let k = Knowledge::default();
        let asked = |only: Option<Vec<CodeActionKind>>| {
            let params = CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: a.uri.parse().unwrap(),
                },
                range: Range::default(),
                context: CodeActionContext {
                    diagnostics: diagnostics(&a, &k, Encoding::Utf8),
                    only,
                    ..Default::default()
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            };
            code_actions(&a, &k, Encoding::Utf8, &params).len()
        };
        assert!(asked(None) > 0);
        assert_eq!(asked(Some(vec![CodeActionKind::QUICKFIX])), asked(None));
        assert_eq!(asked(Some(vec![CodeActionKind::REFACTOR])), 0);
    }

    /// A term whose text is not at its span ([`crate::syntax::Form::Anchor`])
    /// gets no fix written there: a misspelt vocabulary term is fixed when
    /// it is written, not when it is anchored.
    #[test]
    fn an_anchored_term_is_never_quick_fixed() {
        let text = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n<http://example.org/a> rdfs:labl \"x\" .\n";
        let changes = |a: &Analysis| -> Vec<String> {
            fixes_of(a)
                .into_iter()
                .map(|c| c.title)
                .filter(|t| t.starts_with("Change to"))
                .collect()
        };
        let uri = "file:///t/doc.ttl";
        let written = Analysis::new(uri.into(), text, Arc::default(), true);
        assert_eq!(changes(&written), ["Change to 'rdfs:label'"]);
        for syntax in [Syntax::Turtle, Syntax::RdfXml] {
            let anchored = Analysis::anchored(uri, text, syntax);
            assert_eq!(changes(&anchored), Vec::<String>::new(), "{syntax:?}");
        }
    }

    /// No quick fix of any kind in an RDF/XML document, whatever the form
    /// of its references: not even for diagnostics with fix data that a
    /// client sends from before the document became RDF/XML, and not "add
    /// all missing prefixes" (which `check --fix` reads from [`Fixer`] too).
    #[test]
    fn rdfxml_gets_no_quick_fix() {
        use crate::features::rdfxml_fixture as fx;
        let uri = "file:///w/onto.owl";
        let text = format!("{}ex:a foaf:name \"a\" ; skos:note \"b\" .\n", fx::TURTLE);
        let ttl = Analysis::with_syntax(uri.into(), &text, Arc::default(), true, Syntax::Turtle);
        let owl = fx::written(uri, &text);
        let k = Knowledge::default();
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: uri.parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics: diagnostics(&ttl, &k, Encoding::Utf8),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let titles = |a: &Analysis| -> Vec<String> {
            code_actions(a, &k, Encoding::Utf8, &params)
                .into_iter()
                .map(|c| match c {
                    CodeActionOrCommand::CodeAction(c) => c.title,
                    CodeActionOrCommand::Command(c) => c.title,
                })
                .collect()
        };
        let offered = titles(&ttl);
        for title in [
            "Add all missing prefixes",
            "Change to 'rdfs:label'",
            "Trim the label's whitespace",
        ] {
            assert!(
                offered.iter().any(|t| t.starts_with(title)),
                "{title}: {offered:?}"
            );
        }
        assert_eq!(titles(&owl), Vec::<String>::new());
        assert_eq!(titles(&fx::read(uri)), Vec::<String>::new());
        let doc = uri.parse().unwrap();
        assert!(
            Fixer::new(&ttl, &k, Encoding::Utf8, &doc)
                .add_all_missing()
                .is_some()
        );
        assert_eq!(
            Fixer::new(&owl, &k, Encoding::Utf8, &doc).add_all_missing(),
            None
        );
    }

    /// The text after applying the edit of the action titled `title`.
    fn applied(a: &Analysis, actions: &[CodeAction], title: &str) -> String {
        let action = actions
            .iter()
            .find(|c| c.title.starts_with(title))
            .unwrap_or_else(|| {
                let titles: Vec<_> = actions.iter().map(|c| &c.title).collect();
                panic!("no {title:?} in {titles:?}")
            });
        let edits: Vec<TextEdit> = action
            .edit
            .clone()
            .unwrap()
            .changes
            .unwrap()
            .into_values()
            .flatten()
            .collect();
        crate::features::refactor::apply(a, Encoding::Utf8, &edits)
    }

    #[test]
    fn the_prefix_fix_declares_above_the_first_use() {
        let text = "@prefix a: <http://a/> .\nfoaf:x a:p a:o .\n@prefix b: <http://b/> .\nb:y a:p foaf:z .\n";
        let (a, actions) = fixes("file:///t/doc.ttl", text);
        assert_eq!(
            applied(&a, &actions, "Add @prefix foaf:"),
            "@prefix a: <http://a/> .\n@prefix foaf: <http://xmlns.com/foaf/0.1/> .\nfoaf:x a:p a:o .\n@prefix b: <http://b/> .\nb:y a:p foaf:z .\n"
        );
        // With no declaration above the use, the top of the file.
        let text = "# header\nfoaf:x a:p a:o .\n@prefix a: <http://a/> .\n";
        let (a, actions) = fixes("file:///t/doc.ttl", text);
        assert_eq!(
            applied(&a, &actions, "Add @prefix foaf:"),
            "# header\n@prefix foaf: <http://xmlns.com/foaf/0.1/> .\nfoaf:x a:p a:o .\n@prefix a: <http://a/> .\n"
        );
    }

    #[test]
    fn inserted_prefix_lines_follow_the_files_line_ending() {
        let text = "@prefix a: <http://a/> .\r\nfoaf:x a:p rdfs:z .\r\n";
        let (a, actions) = fixes("file:///t/doc.ttl", text);
        let one = applied(&a, &actions, "Add @prefix foaf:");
        assert_eq!(
            one,
            "@prefix a: <http://a/> .\r\n@prefix foaf: <http://xmlns.com/foaf/0.1/> .\r\nfoaf:x a:p rdfs:z .\r\n"
        );
        let all = applied(&a, &actions, "Add all missing prefixes");
        assert_eq!(
            all.matches('\n').count(),
            all.matches("\r\n").count(),
            "{all:?}"
        );
        assert!(all.contains("@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\r\n"));
    }

    #[test]
    fn the_prefix_fix_lands_after_a_lone_cr_line_end() {
        let text = "# c\rex:s sd:p sd:o .";
        let (a, actions) = fixes("file:///t/doc.ttl", text);
        let action = actions
            .iter()
            .find(|c| c.title.starts_with("Add @prefix sd:"));
        let edits = action.unwrap().edit.clone().unwrap().changes.unwrap();
        let start = edits.into_values().flatten().next().unwrap().range.start;
        assert_eq!(start, Position::new(1, 0));
        let fixed = applied(&a, &actions, "Add @prefix sd:");
        assert!(fixed.starts_with("# c\r@prefix sd: <"), "{fixed:?}");
    }

    #[test]
    fn add_all_writes_no_prefixes_into_line_based_syntaxes() {
        let text = "foaf:x rdfs:label foaf:z .\n";
        let (_, ttl) = fixes("file:///t/doc.ttl", text);
        assert!(
            ttl.iter()
                .any(|c| c.title.starts_with("Add all missing prefixes (2)")),
            "{:?}",
            ttl.iter().map(|c| &c.title).collect::<Vec<_>>()
        );
        for uri in ["file:///t/doc.nt", "file:///t/doc.nq"] {
            let (_, actions) = fixes(uri, text);
            assert!(
                actions.iter().all(|c| !c.title.contains("prefix")),
                "{uri}: {:?}",
                actions.iter().map(|c| &c.title).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn the_duplicate_prefix_fix_is_not_titled_unused() {
        let text = "@prefix a: <http://a/> .\n@prefix a: <http://a/> .\na:x a:p a:o .\n";
        let (a, actions) = fixes("file:///t/doc.ttl", text);
        assert!(actions.iter().all(|c| c.title != "Remove unused prefix"));
        assert_eq!(
            applied(&a, &actions, "Remove duplicate prefix"),
            "@prefix a: <http://a/> .\na:x a:p a:o .\n"
        );
        let text = "@prefix a: <http://a/> .\n@prefix b: <http://b/> .\na:x a:p a:o .\n";
        let (_, actions) = fixes("file:///t/doc.ttl", text);
        assert!(actions.iter().any(|c| c.title == "Remove unused prefix"));
    }

    /// The same prefix missing in two objects that share no context is two
    /// fixes, one for each object; two uses in one object are one fix.
    #[test]
    fn each_object_with_an_undefined_prefix_gets_its_own_action() {
        use crate::syntax::Syntax;
        let jsonld = |text: &str| {
            let uri = "file:///t/doc.jsonld".to_string();
            Analysis::with_syntax(uri, text, Arc::default(), true, Syntax::JsonLd)
        };
        let a = jsonld(r#"[{"rdfs:label":"a","rdfs:comment":"c"},{"rdfs:label":"b"}]"#);
        let edits: Vec<TextEdit> = fixes_of(&a)
            .into_iter()
            .filter(|c| c.title.starts_with("Add \"rdfs\""))
            .flat_map(|c| c.edit.unwrap().changes.unwrap().into_values().flatten())
            .collect();
        let at: Vec<u32> = edits.iter().map(|e| e.range.start.character).collect();
        assert_eq!(at, [2, 40]);
        let fixed = crate::features::refactor::apply(&a, Encoding::Utf8, &edits);
        let after = jsonld(&fixed);
        let left = crate::jsonld::lint::undefined_prefixes(&fixed, &after.source_index);
        assert!(left.is_empty(), "{fixed}");
    }

    /// A context that does not propagate still reaches a value object in
    /// its own object: a prefix missing in the datatype of one goes to that
    /// context, not into the value object.
    #[test]
    fn a_prefix_of_a_value_object_goes_to_the_context_that_reaches_it() {
        use crate::syntax::Syntax;
        let jsonld = |text: &str| {
            let uri = "file:///t/doc.jsonld".to_string();
            Analysis::with_syntax(uri, text, Arc::default(), true, Syntax::JsonLd)
        };
        let context = r#""@context":{"@version":1.1,"@propagate":false}"#;
        let value = r#""http://example.org/p":{"@value":"1","@type":"xsd:integer"}"#;
        let a = jsonld(&format!("{{{context},{value}}}"));
        let fixed = applied(&a, &fixes_of(&a), "Add \"xsd\"");
        let xsd = r#""xsd": "http://www.w3.org/2001/XMLSchema#""#;
        assert_eq!(
            fixed,
            format!(r#"{{"@context":{{{xsd}, "@version":1.1,"@propagate":false}},{value}}}"#)
        );
        let after = jsonld(&fixed);
        assert!(after.parsed.errors.is_empty(), "{:?}", after.parsed.errors);
    }

    #[test]
    fn a_jsonld_context_member_is_added_from_the_documents_index() {
        use crate::syntax::Syntax;
        let text = "{\n  \"@context\": {\n    \"ex\": \"http://e.org/\"\n  },\n  \"@id\": \"ex:a\",\n  \"rdfs:label\": \"x\"\n}\n";
        let uri = "file:///t/doc.jsonld";
        let a = Analysis::with_syntax(uri.into(), text, Arc::default(), true, Syntax::JsonLd);
        let k = Knowledge::default();
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: uri.parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics: diagnostics(&a, &k, Encoding::Utf8),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let actions: Vec<CodeAction> = code_actions(&a, &k, Encoding::Utf8, &params)
            .into_iter()
            .filter_map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => Some(c),
                _ => None,
            })
            .collect();
        let fixed = applied(&a, &actions, "Add \"rdfs\"");
        assert!(
            fixed.contains("\"rdfs\": \"http://www.w3.org/2000/01/rdf-schema#\""),
            "{fixed}"
        );
        assert!(
            crate::jsonld::lint::undefined_prefixes(
                &fixed,
                &Analysis::with_syntax(uri.into(), &fixed, Arc::default(), true, Syntax::JsonLd)
                    .source_index
            )
            .is_empty()
        );
    }

    #[test]
    fn fix_data_keeps_its_wire_shape() {
        use serde_json::json;
        let cands = vec![
            PrefixCandidate {
                namespace: "http://a/".into(),
                files: 2,
            },
            PrefixCandidate {
                namespace: "http://b/".into(),
                files: 0,
            },
        ];
        let mut d = Diagnostic {
            source: Some(SOURCE.into()),
            code: Some(NumberOrString::String("undeclared-prefix".into())),
            ..Default::default()
        };
        add_prefix_note(&mut d, "p", &cands, "@prefix");
        assert_eq!(
            d.data,
            Some(json!({
                "prefix": "p",
                "namespace": "http://a/",
                "candidates": [
                    {"namespace": "http://a/", "files": 2},
                    {"namespace": "http://b/", "files": 0},
                ],
            }))
        );
        assert_eq!(
            FixData::of(&d),
            Some(FixData::UndeclaredPrefix {
                prefix: "p".into(),
                namespace: "http://a/".into(),
                candidates: cands,
            })
        );
        // An older diagnostic: one namespace, no candidate list.
        d.data = Some(json!({"prefix": "p", "namespace": "http://old/"}));
        let Some(FixData::UndeclaredPrefix { candidates, .. }) = FixData::of(&d) else {
            panic!("{:?}", d.data)
        };
        assert_eq!(candidates[0].namespace, "http://old/");
        // The code decides the variant; a foreign diagnostic carries none.
        let mut r = Diagnostic {
            source: Some(SOURCE.into()),
            code: Some(NumberOrString::String("unknown-term".into())),
            ..Default::default()
        };
        FixData::Replace {
            replace: "rdfs:label".into(),
            was: "rdfs:labl".into(),
        }
        .attach(&mut r);
        assert_eq!(
            r.data,
            Some(json!({"replace": "rdfs:label", "was": "rdfs:labl"}))
        );
        assert!(matches!(FixData::of(&r), Some(FixData::Replace { .. })));
        // Without the text it was made for, a replacement is no fix.
        let mut old = r.clone();
        old.data = Some(json!({"replace": "rdfs:label"}));
        assert_eq!(FixData::of(&old), None);
        r.source = Some("other".into());
        assert_eq!(FixData::of(&r), None);
    }

    /// A document kept without its tokens is lexed once for all its fixes,
    /// not once per fix.
    #[test]
    fn the_fixes_of_a_document_without_tokens_lex_it_once() {
        let unused: String = (0..200)
            .map(|i| format!("@prefix p{i}: <http://example.org/p{i}/> .\n"))
            .collect();
        let text = format!("{unused}<http://example.org/s> <http://example.org/p> 1 .\n");
        let uri: Uri = "file:///t/doc.ttl".parse().unwrap();
        let a = Analysis::new(uri.to_string(), &text, Arc::default(), false);
        let k = Knowledge::default();
        let found = diagnostics(&a, &k, Encoding::Utf8);
        let fixer = Fixer::new(&a, &k, Encoding::Utf8, &uri);
        crate::syntax::lexer::LEXED.with(|c| c.set(0));
        let fixes: usize = found.iter().map(|d| fixer.for_diagnostic(d).len()).sum();
        assert_eq!(fixes, 200);
        let lexed = crate::syntax::lexer::LEXED.with(|c| c.get());
        // The text once, then a line or so around each fix.
        assert!(
            lexed < 4 * text.len(),
            "{lexed} bytes lexed for {}",
            text.len()
        );
        assert!(!a.has_tokens());
    }

    #[test]
    fn a_diagnostics_fixes_do_not_include_the_file_wide_action() {
        let text = "foaf:x rdfs:label foaf:z .\n";
        let uri: Uri = "file:///t/doc.ttl".parse().unwrap();
        let a = Analysis::new(uri.to_string(), text, Arc::default(), true);
        let k = Knowledge::default();
        let fixer = Fixer::new(&a, &k, Encoding::Utf8, &uri);
        let found = diagnostics(&a, &k, Encoding::Utf8);
        let undeclared: Vec<_> = found
            .iter()
            .filter(|d| d.code == Some(NumberOrString::String("undeclared-prefix".into())))
            .collect();
        assert!(undeclared.len() >= 2);
        for d in undeclared {
            let fixes = fixer.for_diagnostic(d);
            assert!(!fixes.is_empty());
            assert!(
                fixes
                    .iter()
                    .all(|f| f.diagnostics.as_deref() == Some(std::slice::from_ref(d))),
                "{fixes:?}"
            );
        }
        assert!(fixer.add_all_missing().is_some());
    }

    #[test]
    fn the_prefix_fix_never_splits_a_statement_or_string() {
        for text in [
            "@prefix ex: <http://ex/> . ex:s\n  foaf:knows ex:o .\n",
            "@prefix ex: <http://ex/> . ex:s ex:p \"\"\"a\nb\"\"\" .\nex:t foaf:knows ex:o .\n",
        ] {
            let (a, actions) = fixes("file:///t/doc.ttl", text);
            let after = applied(&a, &actions, "Add @prefix foaf:");
            let p = crate::syntax::parse(&after, &Default::default(), Default::default());
            assert!(p.errors.is_empty(), "{after:?}");
            assert!(p.prefix_uses.iter().all(|u| u.resolved), "{after:?}");
        }
    }

    /// The edit of the code action titled `title` among `actions`, applied
    /// to the query `q`.
    fn applied_to_query(
        q: &crate::analysis::SparqlAnalysis,
        actions: Vec<CodeActionOrCommand>,
        title: &str,
    ) -> String {
        let action = actions
            .into_iter()
            .find_map(|c| match c {
                CodeActionOrCommand::CodeAction(c) if c.title.starts_with(title) => Some(c),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {title:?}"));
        let mut edits: Vec<(u32, u32, String)> = action
            .edit
            .unwrap()
            .changes
            .unwrap()
            .into_values()
            .flatten()
            .map(|e| {
                let at = |p| q.offset(Encoding::Utf8, p).unwrap();
                (at(e.range.start), at(e.range.end), e.new_text)
            })
            .collect();
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        let mut out = q.text().to_string();
        for (s, e, t) in edits {
            out.replace_range(s as usize..e as usize, &t);
        }
        out
    }

    /// A directive alone on its line goes with its line, whatever ends the line.
    #[test]
    fn a_removed_prefix_takes_its_line_with_any_line_end() {
        for end in ["\n", "\r\n", "\r"] {
            let text = format!(
                "@prefix ex: <http://e/> .{end}@prefix u: <http://u/> .{end}ex:s ex:p ex:o .{end}"
            );
            let (a, actions) = fixes("file:///t/doc.ttl", &text);
            let out = applied(&a, &actions, "Remove unused prefix");
            let want = format!("@prefix ex: <http://e/> .{end}ex:s ex:p ex:o .{end}");
            assert_eq!(out, want, "{end:?}");
        }
    }

    /// Chaos, seed 1101 (Turtle iteration 48985): a statement that ends in
    /// a string with no dot, then a `PREFIX` line, then `@prefix`. Without
    /// the `PREFIX` line, that `@prefix` is the string's language tag: the
    /// unused prefix is not removed. With the dot, it is.
    #[test]
    fn a_prefix_that_keeps_the_next_one_a_directive_stays() {
        let text = "@prefix ex: <http://e/> .\nex:s ex:p \"1.2\" # no dot\nPREFIX u: <http://u/>\n@prefix sh: <http://www.w3.org/ns/shacl#> .\nex:s sh:p ex:o .\n";
        let (_, actions) = fixes("file:///t/doc.ttl", text);
        let titles: Vec<_> = actions.iter().map(|c| c.title.as_str()).collect();
        assert!(!titles.contains(&"Remove unused prefix"), "{titles:?}");
        let ends = |t: &str| no_string_before(t, t.len());
        assert!(ends("@prefix o: <http://o#> .\n"));
        assert!(!ends("ex:s ex:p \"1.2\" # no dot\n"));
        assert!(!ends("ex:s ex:p \"a\"\n"));
        assert!(!ends("VERSION\n"));
        // Review: after `VERSION`, a string takes no tag; without the
        // `PREFIX` line between, `@prefix` would read otherwise.
        let version = "VERSION\nPREFIX u: <http://u/>\n\"1.2\"\n@prefix ex: <http://e/> .\n";
        let (_, actions) = fixes("file:///t/doc.ttl", version);
        let titles: Vec<_> = actions.iter().map(|c| c.title.as_str()).collect();
        assert!(!titles.contains(&"Remove unused prefix"), "{titles:?}");
        let dot = text.replace("\"1.2\" ", "\"1.2\" . ");
        let (a, actions) = fixes("file:///t/doc.ttl", &dot);
        assert!(!applied(&a, &actions, "Remove unused prefix").contains("PREFIX u:"));
    }

    /// Removing a directive between two names keeps them apart.
    #[test]
    fn a_removed_prefix_leaves_its_neighbours_apart() {
        for (text, want) in [
            (
                "@prefix ex: <http://e/> .\nex:s ex:p ex:o.@prefix u: <http://u/> .ex:t ex:p ex:o .\n",
                "@prefix ex: <http://e/> .\nex:s ex:p ex:o. ex:t ex:p ex:o .\n",
            ),
            (
                "@prefix ex: <http://e/> .\n@prefix e1: <http://e1/> .\nex:s ex:p 1.PREFIX u: <http://u/>e1:x ex:p ex:o .\n",
                "@prefix ex: <http://e/> .\n@prefix e1: <http://e1/> .\nex:s ex:p 1. e1:x ex:p ex:o .\n",
            ),
        ] {
            let (a, actions) = fixes("file:///t/doc.ttl", text);
            let out = applied(&a, &actions, "Remove unused prefix");
            assert_eq!(out, want);
            let p = crate::syntax::parse(&out, &Default::default(), Default::default());
            assert!(p.errors.is_empty() && p.triples.len() == 2, "{out}");
        }
        let text = "PREFIX ex: <http://e/>\nPREFIX u: <http://u/>SELECT * { ex:s ?p ?o }\n";
        let q = crate::analysis::SparqlAnalysis::new("file:///t/q.rq".into(), text, Arc::default());
        let k = Knowledge::default();
        let diagnostics =
            crate::sparql::features::diagnostics(&q, &k, Encoding::Utf8, &Default::default());
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: "file:///t/q.rq".parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics,
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let actions = crate::sparql::features::code_actions(&q, &k, Encoding::Utf8, &params, false);
        assert_eq!(
            applied_to_query(&q, actions, "Remove unused prefix"),
            "PREFIX ex: <http://e/>\nSELECT * { ex:s ?p ?o }\n"
        );
    }

    /// "Change to" a full IRI after `<` leaves `<` the operator: the query
    /// parses. The workspace describes `<http://e/label~>`, which no prefixed
    /// name spells, so "did you mean" for `ex:labell` is the full IRI.
    #[test]
    fn a_change_to_a_full_iri_keeps_the_operator_apart() {
        let mut vocab = String::from("@prefix ex: <http://e/> .\n<http://e/label~> ex:p \"x\" .\n");
        for t in [
            "p", "alpha", "beta", "gamma", "delta", "kappa", "omega", "sigma",
        ] {
            vocab.push_str(&format!("ex:{t} ex:p \"x\" .\n"));
        }
        let v = Analysis::new("file:///t/vocab.ttl".into(), &vocab, Arc::default(), false);
        let mut k = Knowledge::default();
        k.set(
            "file:///t/vocab.ttl",
            crate::knowledge::Source::Disk,
            Arc::new(v),
        );
        let text = "PREFIX ex: <http://e/>\nSELECT * { ?a ex:p ?o FILTER(?a<ex:labell) }\n";
        let q = crate::analysis::SparqlAnalysis::new("file:///t/q.rq".into(), text, Arc::default());
        let diagnostics =
            crate::sparql::features::diagnostics(&q, &k, Encoding::Utf8, &Default::default());
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: "file:///t/q.rq".parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics,
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let actions = crate::sparql::features::code_actions(&q, &k, Encoding::Utf8, &params, false);
        let out = applied_to_query(&q, actions, "Change to");
        assert_eq!(
            out,
            "PREFIX ex: <http://e/>\nSELECT * { ?a ex:p ?o FILTER(?a<<http://e/label~>) }\n"
        );
        assert!(
            spargebra::SparqlParser::new().parse_query(&out).is_ok(),
            "{out}"
        );
    }

    /// The quick fixes the diagnostics of `old` get on the document `new`:
    /// a client that edited the text and asks for actions before the new
    /// diagnostics arrive.
    fn replayed(old: &str, new: &str) -> Vec<String> {
        let uri = "file:///t/doc.ttl";
        let before = Analysis::new(uri.into(), old, Arc::default(), true);
        let after = Analysis::new(uri.into(), new, Arc::default(), true);
        let k = Knowledge::default();
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier {
                uri: uri.parse().unwrap(),
            },
            range: Range::default(),
            context: CodeActionContext {
                diagnostics: diagnostics(&before, &k, Encoding::Utf8),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        code_actions(&after, &k, Encoding::Utf8, &params)
            .into_iter()
            .map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => c.title,
                CodeActionOrCommand::Command(c) => c.title,
            })
            .collect()
    }

    /// A diagnostic made for an older text gets no fix: its range no longer
    /// converts exactly, the declaration is used now or no longer a
    /// duplicate, or other text stands where the replacement goes.
    #[test]
    fn a_diagnostic_of_an_older_text_gets_no_fix() {
        let none = Vec::<String>::new();
        // The removed line is shorter now: the range would clamp onto it.
        assert_eq!(
            replayed("@prefix p: <urn:p:> .\n", "<urn:s> <urn:p> 1 .\n"),
            none
        );
        assert_eq!(replayed("foaf:x <urn:p> 1 .\n", "x\n"), none);
        // A refused diagnostic leaves the fix to the next one of its prefix.
        let fixes = replayed(
            "foaf:x <urn:p> 1 .\nfoaf:y <urn:p> 2 .\n",
            "x\nfoaf:y <urn:p> 2 .\n",
        );
        assert_eq!(fixes.len(), 1, "{fixes:?}");
        assert!(fixes[0].starts_with("Add @prefix foaf:"), "{fixes:?}");
        // The same span, but the prefix is used now.
        assert_eq!(
            replayed(
                "@prefix p: <urn:p:> .\n<urn:s> <urn:p> 1 .\n",
                "@prefix p: <urn:p:> .\np:s <urn:p> 1 .\n"
            ),
            none
        );
        // The same span, but it binds another namespace than the first.
        assert_eq!(
            replayed(
                "@prefix a: <http://a/> .\n@prefix a: <http://a/> .\na:x a:p a:o .\n",
                "@prefix a: <http://a/> .\n@prefix a: <http://b/> .\na:x a:p a:o .\n"
            ),
            none
        );
        // Other text of the same length where the term was.
        let rdfs = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
        assert_eq!(
            replayed(
                &format!("{rdfs}<urn:a> rdfs:labl \"x\" .\n"),
                &format!("{rdfs}<urn:a> <urn:abc> \"x\" .\n")
            ),
            none
        );
        assert_eq!(
            replayed(
                &format!("{rdfs}<urn:a> rdfs:label \" x\" .\n"),
                &format!("{rdfs}<urn:a> rdfs:label \"yx\" .\n")
            ),
            none
        );
        // The text it was made for still gets every fix.
        for (text, title) in [
            (
                "@prefix p: <urn:p:> .\n<urn:s> <urn:p> 1 .\n",
                "Remove unused prefix",
            ),
            (
                "@prefix a: <http://a/> .\n@prefix a: <http://a/> .\na:x a:p a:o .\n",
                "Remove duplicate prefix",
            ),
            (
                &format!("{rdfs}<urn:a> rdfs:labl \"x\" .\n"),
                "Change to 'rdfs:label'",
            ),
            (
                &format!("{rdfs}<urn:a> rdfs:label \" x\" .\n"),
                "Trim the label's whitespace",
            ),
        ] {
            assert_eq!(replayed(text, text), [title], "{text}");
        }
    }

    /// A1/A4/A4-13: a `label-whitespace` fix is made for a label. Replayed
    /// on a text where the same bytes are the value of another property,
    /// it would rewrite data: no fix.
    #[test]
    fn a_label_fix_replayed_on_a_literal_that_is_no_label_gets_no_fix() {
        let head = "@prefix ex: <http://example.org/> .\n\
                    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
        let label = format!("{head}ex:a rdfs:label \" x \" .\n");
        let code = format!("{head}ex:a ex:code    \" x \" .\n");
        assert_eq!(label.find("\" x \""), code.find("\" x \""));
        let trims = |fixes: Vec<String>| fixes.iter().any(|t| t.starts_with("Trim"));
        assert!(!trims(replayed(&label, &code)));
        assert!(trims(replayed(&label, &label)));
    }

    /// A spelling fix is made for the IRI the name had. After the prefix
    /// binds another namespace, the same bytes name another term: no fix.
    #[test]
    fn a_spelling_fix_replayed_under_another_prefix_binding_gets_no_fix() {
        let doc = |ns: &str| format!("@prefix s: <{ns}> .\n<urn:a> s:nam \"x\" .\n");
        let (schema, other) = (doc("http://schema.org/"), doc("http://schemb.org/"));
        assert_eq!(replayed(&schema, &other), Vec::<String>::new());
        assert_eq!(replayed(&schema, &schema), ["Change to 's:name'"]);
    }

    /// A position converts exactly only where it names a character boundary
    /// of the text: what [`Analysis::offset`] clamps is `None`.
    #[test]
    fn an_exact_offset_is_never_clamped() {
        let text = "ab\r\nx😀y\nz";
        let a = Analysis::new("file:///t/doc.ttl".into(), text, Arc::default(), true);
        let at = |enc, line, col| a.exact_offset(enc, Position::new(line, col));
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            assert_eq!(at(enc, 0, 2), Some(2), "end of a line's content");
            assert_eq!(at(enc, 0, 3), None, "inside its line break");
            assert_eq!(at(enc, 2, 1), Some(text.len() as u32), "end of the file");
            assert_eq!(at(enc, 2, 2), None, "past the end of the file");
            assert_eq!(at(enc, 3, 0), None, "a line past the end");
        }
        assert_eq!(at(Encoding::Utf16, 1, 3), Some(9));
        assert_eq!(at(Encoding::Utf16, 1, 2), None, "inside a surrogate pair");
        assert_eq!(at(Encoding::Utf8, 1, 5), Some(9));
        assert_eq!(at(Encoding::Utf8, 1, 2), None, "inside a character");
        assert_eq!(a.offset(Encoding::Utf8, Position::new(1, 2)), Some(5));
    }

    /// The prefix fixes hold exactly where the diagnostics do: a prefix used
    /// only in a statement that error recovery skipped is not unused, so a
    /// diagnostic that says so is refused.
    #[test]
    fn a_prefix_fix_follows_what_the_diagnostics_say_now() {
        let text = "@prefix u: <http://u/> .\n@prefix dct: <http://purl.org/dc/terms/> .\n.ex:a) dct:title \"x\" .\n";
        let uri: Uri = "file:///t/doc.ttl".parse().unwrap();
        let a = Analysis::new(uri.to_string(), text, Arc::default(), true);
        let k = Knowledge::default();
        let fixer = Fixer::new(&a, &k, Encoding::Utf8, &uri);
        let unused = |decl: &str| {
            let at = text.find(decl).unwrap() as u32;
            let span = a
                .parsed
                .prefixes
                .iter()
                .find(|p| p.span.start == at)
                .unwrap()
                .span;
            Diagnostic {
                range: a.range(Encoding::Utf8, span),
                source: Some(SOURCE.into()),
                code: Some(NumberOrString::String("unused-prefix".into())),
                ..Default::default()
            }
        };
        let flagged: Vec<Range> = diagnostics(&a, &k, Encoding::Utf8)
            .into_iter()
            .filter(|d| d.code == Some(NumberOrString::String("unused-prefix".into())))
            .map(|d| d.range)
            .collect();
        assert_eq!(flagged, [unused("@prefix u:").range]);
        assert_eq!(fixer.for_diagnostic(&unused("@prefix u:")).len(), 1);
        assert_eq!(fixer.for_diagnostic(&unused("@prefix dct:")).len(), 0);
    }

    /// An `undeclared-prefix` diagnostic from before the user declared the
    /// prefix gets no fix: it would add a second declaration that rebinds
    /// the prefix.
    #[test]
    fn a_stale_undeclared_prefix_diagnostic_gets_no_fix() {
        let uri: Uri = "file:///t/doc.ttl".parse().unwrap();
        let k = Knowledge::default();
        let before = Analysis::new(
            uri.to_string(),
            "# namespace\nfoaf:x <urn:p> 1 .\n",
            Arc::default(),
            true,
        );
        let stale: Vec<Diagnostic> = diagnostics(&before, &k, Encoding::Utf8)
            .into_iter()
            .filter(|d| d.code == Some(NumberOrString::String("undeclared-prefix".into())))
            .collect();
        assert_eq!(stale.len(), 1);
        let fixer = Fixer::new(&before, &k, Encoding::Utf8, &uri);
        assert!(!fixer.for_diagnostic(&stale[0]).is_empty());
        let after = Analysis::new(
            uri.to_string(),
            "@prefix foaf: <https://example.org/custom/> .\nfoaf:x <urn:p> 1 .\n",
            Arc::default(),
            true,
        );
        let fixer = Fixer::new(&after, &k, Encoding::Utf8, &uri);
        assert_eq!(fixer.for_diagnostic(&stale[0]), Vec::<CodeAction>::new());
    }

    /// A prefix diagnostic of one syntax family gets no fix in a document
    /// that is now read as the other (a `.rdf` file whose text went from
    /// JSON-LD to Turtle, or back): the fix would write the other syntax.
    #[test]
    fn a_prefix_diagnostic_of_another_syntax_family_gets_no_fix() {
        let uri: Uri = "file:///t/doc.rdf".parse().unwrap();
        let k = Knowledge::default();
        let jsonld = "{\"@context\": {\"a\": \"urn:a\"}, \"@id\": \"foaf:me\"}\n";
        let at = jsonld.find("foaf").unwrap();
        let turtle = format!("<urn:s> <urn:p>{}foaf:me .\n", " ".repeat(at - 15));
        assert_eq!(turtle.find("foaf"), Some(at));
        let read = |text: &str| Analysis::new(uri.to_string(), text, Arc::default(), true);
        let (jsonld, turtle) = (read(jsonld), read(&turtle));
        assert_eq!(
            (jsonld.parsed.syntax, turtle.parsed.syntax),
            (Syntax::JsonLd, Syntax::Turtle)
        );
        for (before, after, code) in [
            (&jsonld, &turtle, jsonld::lint::UNDEFINED_PREFIX),
            (&turtle, &jsonld, "undeclared-prefix"),
        ] {
            let stale: Vec<Diagnostic> = diagnostics(before, &k, Encoding::Utf8)
                .into_iter()
                .filter(|d| d.code == Some(NumberOrString::String(code.into())))
                .collect();
            assert_eq!(stale.len(), 1, "{code}");
            let fixer = Fixer::new(before, &k, Encoding::Utf8, &uri);
            assert!(!fixer.for_diagnostic(&stale[0]).is_empty(), "{code}");
            let fixer = Fixer::new(after, &k, Encoding::Utf8, &uri);
            let titles: Vec<_> = fixer
                .for_diagnostic(&stale[0])
                .into_iter()
                .map(|c| c.title)
                .collect();
            assert_eq!(titles, Vec::<String>::new(), "{code}");
        }
    }

    /// The same in JSON-LD: a prefix the `@context` defines now gets no
    /// second member.
    #[test]
    fn a_stale_undefined_prefix_diagnostic_gets_no_fix() {
        let uri: Uri = "file:///t/doc.jsonld".parse().unwrap();
        let k = Knowledge::default();
        let before = Analysis::new(
            uri.to_string(),
            "{\"@context\": {\"a\": \"urn:a\"},\n \"@id\": \"foaf:me\"}\n",
            Arc::default(),
            true,
        );
        let stale: Vec<Diagnostic> = diagnostics(&before, &k, Encoding::Utf8)
            .into_iter()
            .filter(|d| {
                d.code
                    == Some(NumberOrString::String(
                        jsonld::lint::UNDEFINED_PREFIX.into(),
                    ))
            })
            .collect();
        assert_eq!(stale.len(), 1);
        let fixer = Fixer::new(&before, &k, Encoding::Utf8, &uri);
        assert!(!fixer.for_diagnostic(&stale[0]).is_empty());
        let after = Analysis::new(
            uri.to_string(),
            "{\"@context\": {\"foaf\": \"https://example.org/custom/\"},\n \"@id\": \"foaf:me\"}\n",
            Arc::default(),
            true,
        );
        let fixer = Fixer::new(&after, &k, Encoding::Utf8, &uri);
        assert_eq!(fixer.for_diagnostic(&stale[0]), Vec::<CodeAction>::new());
        // B1/S10/S10b-1: nor when the context is now one that did not load,
        // which may define the prefix.
        let offline = Analysis::new(
            uri.to_string(),
            "{\"@context\": \"http://127.0.0.1:9/ctx.jsonld\",\n \"@id\": \"foaf:me\"}\n",
            Arc::default(),
            true,
        );
        let fixer = Fixer::new(&offline, &k, Encoding::Utf8, &uri);
        assert_eq!(fixer.for_diagnostic(&stale[0]), Vec::<CodeAction>::new());
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    use crate::features::diagnostics::diagnostics;
    use std::sync::Arc;

    /// The fix's title names the keyword the edit inserts: `PREFIX` in a
    /// document whose declarations are SPARQL-style.
    #[test]
    fn the_prefix_fix_is_titled_with_the_keyword_it_inserts() {
        for (text, keyword) in [
            ("PREFIX a: <http://a/>\nfoaf:x a:p a:o .\n", "PREFIX"),
            ("@prefix a: <http://a/> .\nfoaf:x a:p a:o .\n", "@prefix"),
        ] {
            let uri: Uri = "file:///t/doc.ttl".parse().unwrap();
            let a = Analysis::new(uri.to_string(), text, Arc::default(), true);
            let k = Knowledge::default();
            let fixer = Fixer::new(&a, &k, Encoding::Utf8, &uri);
            let found = diagnostics(&a, &k, Encoding::Utf8);
            let d = found
                .iter()
                .find(|d| d.code == Some(NumberOrString::String("undeclared-prefix".into())))
                .unwrap();
            let fix = &fixer.for_diagnostic(d)[0];
            let inserted: Vec<String> = fix
                .edit
                .clone()
                .unwrap()
                .changes
                .unwrap()
                .into_values()
                .flatten()
                .map(|e| e.new_text)
                .collect();
            assert!(
                inserted[0].starts_with(&format!("{keyword} foaf:")),
                "{inserted:?}"
            );
            assert!(
                fix.title.starts_with(&format!("Add {keyword} foaf: <")),
                "{}",
                fix.title
            );
        }
    }
}
