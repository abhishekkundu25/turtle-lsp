//! Rename in JSON-LD: the edits that rename an IRI or a term in one text,
//! from the document's [`SourceIndex`]. The editor feature
//! (`features::navigation`) gathers them across the workspace.
//!
//! - **An IRI** ([`iri_edits`]): every use keeps its form. A compact IRI is
//!   shortened with the context's prefixes, a `@vocab`-relative word stays
//!   relative while the new IRI is under `@vocab`, an absolute IRI stays
//!   absolute (JSON has no `<...>`), a relative `@id` stays relative to the
//!   base while it can. A use through a term is left alone: its
//!   definition's IRI is rewritten once, in its own form.
//! - **A term or keyword alias** ([`term_edits`]): its definition's key,
//!   every use that resolves to that definition (only the prefix part of a
//!   compact IRI), and what the contexts write with it: a definition's
//!   `@id`, `@reverse`, `@type`, `@index` or `@nest`, `@vocab`, and
//!   compact-IRI keys of the term as a prefix.
//!
//! What the contexts write with a term is read from the strings expansion
//! recorded ([`SourceIndex::context_strings`]), each with the definition it
//! names where it is written: a term of another scope with the same name is
//! left alone, and so is anything in a `@json` literal. Each text is parsed
//! once per call, and the helpers read that tree.
//!
//! Each rewritten form is checked by expanding it again in the active
//! context of the use: a form that would not give the new IRI (or that is a
//! term, which would bring the term's coercions) is not written. Where the
//! context cannot be trusted (the old form does not expand to the old IRI
//! in it), only the absolute IRI is tried. When no form passes, the rename
//! is refused. Strings are compared as JSON reads them, escapes decoded,
//! and written with [`json::escape`].

use super::context::{ActiveContext, TermDefinition, compact_split, expand_iri};
use super::json::{self, Json, Value};
use super::source::{
    ContextRole, ContextString, DefId, Definition, Origin, SourceIndex, Use, UseKind, UseRole,
};
use crate::syntax::Span;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::sync::Arc;

/// The JSON tree of a text, parsed when first needed and once for a whole
/// rename.
struct Tree<'t> {
    text: &'t str,
    root: OnceCell<Option<Json>>,
}

impl<'t> Tree<'t> {
    fn new(text: &'t str) -> Tree<'t> {
        Tree {
            text,
            root: OnceCell::new(),
        }
    }

    fn root(&self) -> Option<&Json> {
        self.root
            .get_or_init(|| json::parse(self.text).root)
            .as_ref()
    }
}

/// A text edit: `span` of the text named by `origin` (this document's, or a
/// workspace context file's) becomes `text`, already escaped for a JSON
/// string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) origin: Origin,
    pub(crate) span: Span,
    pub(crate) text: String,
}

/// The value of the string whose text between the quotes is at `span`.
fn value_at(text: &str, span: Span) -> Cow<'_, str> {
    json::value(
        text.get(span.start as usize..span.end as usize)
            .unwrap_or_default(),
    )
}

/// The text at `span`, when it is written without escapes (so it is the
/// string's value).
fn raw(text: &str, span: Span) -> Option<&str> {
    text.get(span.start as usize..span.end as usize)
        .filter(|s| !s.contains('\\'))
}

// ---- IRIs ----

/// The edits in a JSON-LD document (`text`, indexed as `ix`) that rename IRI
/// `old` to `new`. Definitions in a workspace context file are edited in
/// its text, which `context_text` gives by URL. `Err` (and no edits) when a
/// use of `old` cannot be rewritten: through a term of a bundled or remote
/// context, a datatype coerced by a term's `@type`, a context file's term
/// whose key is its IRI, a term also used as a prefix; or when the rename
/// would give an object two equal keys.
pub(crate) fn iri_edits(
    text: &str,
    ix: &SourceIndex,
    old: &str,
    new: &str,
    context_text: &mut dyn FnMut(&str) -> Option<Arc<str>>,
) -> Result<Vec<Edit>, String> {
    let tree = Tree::new(text);
    let mut edits = Vec::new();
    // Each definition a use goes through, once.
    let mut through: Vec<DefId> = Vec::new();
    let mut seen = FxHashSet::default();
    for u in &ix.uses {
        // A datatype a term coerces its values to is written in the
        // term's definition, not at a use.
        if let Some(id) = u.definition()
            && seen.insert(id)
            && term_definition(ix, ix.definition(id))
                .is_some_and(|td| td.type_mapping.as_deref() == Some(old))
        {
            return Err(format!(
                "<{old}> is the datatype of the term '{}' (its @type), which rename does not edit",
                ix.definition(id).term
            ));
        }
        if u.iri.as_deref() != Some(old) {
            continue;
        }
        match u.kind {
            UseKind::Term { definition } => {
                if !through.contains(&definition) {
                    through.push(definition);
                }
            }
            UseKind::Compact { .. }
            | UseKind::VocabRelative
            | UseKind::Absolute
            | UseKind::Relative => {
                let written = value_at(text, u.span);
                let written = rewrite_use(ix.context_at(u.span.start), &written, u, new)?;
                edits.push(Edit {
                    origin: Origin::Document,
                    span: u.span,
                    text: json::escape(&written),
                });
            }
            UseKind::Keyword | UseKind::Alias { .. } | UseKind::BlankNode => {}
        }
    }
    // A definition of the document that no use goes through has the IRI
    // too, when it is in force somewhere. Not a prefix of compact IRIs, or
    // one that can be (other documents may write them with it): its IRI
    // is their namespace, which stays.
    let unused = (ix.definitions.iter().enumerate())
        .filter(|(_, d)| d.origin == Origin::Document && d.iri_span.is_some())
        .filter(|(_, d)| d.iri.as_deref() == Some(old))
        .filter(|(_, d)| in_force(ix, d).is_some_and(|(_, t)| !t.prefix))
        .map(|(i, _)| DefId(i as u32))
        .filter(|id| !through.contains(id) && !is_namespace(ix, *id))
        .collect::<Vec<_>>();
    for id in through.into_iter().chain(unused) {
        definition_edits(&tree, ix, id, new, context_text, &mut edits)?;
    }
    // An `@index` value gives the property of each node of a map, with no
    // text at the map: it is renamed where it is written.
    let index_edit = |ctx: &ActiveContext, written: &str, origin: Origin, span: Span| {
        let gives = |c: &str| expand_iri(ctx, c, false, true).as_deref() == Some(new);
        let iri = pick(ctx, new, definition_forms(ctx, written, new), gives)
            .ok_or_else(|| format!("<{new}> can't be written as an @index here"))?;
        let text = json::escape(&iri);
        Ok::<_, String>(Edit { origin, span, text })
    };
    for (span, ctx) in unused_index_values(text, ix, old) {
        edits.push(index_edit(
            ctx,
            &value_at(text, span),
            Origin::Document,
            span,
        )?);
    }
    for (id, ctx) in index_definitions(ix, old) {
        let d = ix.definition(id);
        let (Origin::File(url) | Origin::Remote(url)) = &d.origin else {
            continue;
        };
        let refused = |why: &str| format!("<{old}> is the @index of '{}' in {url}: {why}", d.term);
        if matches!(d.origin, Origin::Remote(_)) {
            return Err(refused("that context is not in the workspace"));
        }
        // A map in another context may read it as another property.
        let one_way = (ix.index_maps.iter()).all(|(i, iri)| *i != id || **iri == *old);
        let Some(ctx) = ctx.filter(|_| one_way) else {
            return Err(refused("the document's maps read it in more than one way"));
        };
        let source = context_text(url).ok_or_else(|| refused("it can't be read"))?;
        let tree = Tree::new(&source);
        let index = tree
            .root()
            .and_then(|r| definition_body(r, d.key)?.as_object()?.get("@index"));
        let mut at = index
            .filter(|m| m.value.as_str().is_some())
            .map(|m| m.value.inner);
        // A value that is a term follows the term: its IRI is renamed.
        if let Some(t) = at.and_then(|s| ctx.term(&value_at(&source, s))) {
            at = t.iri_span.filter(|_| t.source.as_deref() == Some(&**url));
        }
        let written = at.map(|s| value_at(&source, s));
        let gives_old = |w: &str| expand_iri(ctx, w, false, true).as_deref() == Some(old);
        let (Some(span), Some(written)) = (at, written.filter(|w| gives_old(w))) else {
            return Err(refused("it is not written there as it was read"));
        };
        edits.push(index_edit(ctx, &written, d.origin.clone(), span)?);
    }
    let here: Vec<(Span, &str)> = edits
        .iter()
        .filter(|e| e.origin == Origin::Document)
        .map(|e| (e.span, e.text.as_str()))
        .collect();
    if let Some(root) = tree.root() {
        check_duplicate_keys(root, &here)?;
    }
    Ok(edits)
}

/// The `@index` values of the definitions of `ix`'s text that give the
/// property `old` and that no map of the text uses (a map records its use
/// there): those of a context file read as its own document. Each with the
/// context it is read in. A value that is a term is not one: it follows
/// the term's definition.
pub(crate) fn unused_index_values<'i>(
    text: &str,
    ix: &'i SourceIndex,
    old: &str,
) -> Vec<(Span, &'i ActiveContext)> {
    let index = |c: &&ContextString| c.role == ContextRole::Index && c.term.is_none();
    (ix.context_strings.iter().filter(index))
        .filter(|c| ix.use_at(c.span.start).is_none())
        .filter_map(|c| Some((c.span, ix.context_at(c.span.start)?)))
        .filter(|(s, ctx)| {
            expand_iri(ctx, &value_at(text, *s), false, true).as_deref() == Some(old)
        })
        .collect()
}

/// The definitions of other texts whose `@index` gives the property `old`
/// to the nodes of a map of `ix`'s document (with no text there), each
/// with the context it is read in, when one is known.
pub(crate) fn index_definitions<'i>(
    ix: &'i SourceIndex,
    old: &str,
) -> Vec<(DefId, Option<&'i ActiveContext>)> {
    #[cfg(test)]
    WALKED.with(|w| w.set(w.get() + ix.index_maps.len()));
    (ix.index_maps.iter())
        .filter(|(_, iri)| **iri == *old)
        .map(|&(id, _)| (id, in_force(ix, ix.definition(id)).map(|(ctx, _)| ctx)))
        .collect()
}

#[cfg(test)]
thread_local! {
    /// Index maps and scopes this thread's `@index` lookups have read: a
    /// cost without a clock.
    static WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `Err` when `edits` (each the inside of a JSON string, escaped) would
/// make a key of a JSON object of `root` equal to another key of that
/// object, as JSON reads them: with their escapes decoded.
fn check_duplicate_keys(root: &Json, edits: &[(Span, &str)]) -> Result<(), String> {
    fn walk(v: &Json, edits: &FxHashMap<Span, &str>) -> Result<(), String> {
        match &v.value {
            Value::Object(o) => {
                let mut keys: Vec<(Cow<str>, bool)> = Vec::with_capacity(o.members.len());
                for m in &o.members {
                    keys.push(match edits.get(&m.key_inner) {
                        Some(t) => (json::value(t), true),
                        None => (Cow::Borrowed(&*m.key), false),
                    });
                }
                if keys.iter().any(|(_, changed)| *changed) {
                    let mut count: FxHashMap<&str, u32> = FxHashMap::default();
                    for (k, _) in &keys {
                        *count.entry(k).or_default() += 1;
                    }
                    if let Some((k, _)) =
                        keys.iter().find(|(k, changed)| *changed && count[&**k] > 1)
                    {
                        return Err(format!(
                            "the rename would write the key \"{k}\" twice in one object"
                        ));
                    }
                }
                o.members.iter().try_for_each(|m| walk(&m.value, edits))
            }
            Value::Array(a) => a.items.iter().try_for_each(|i| walk(i, edits)),
            _ => Ok(()),
        }
    }
    if edits.is_empty() {
        return Ok(());
    }
    let by_span: FxHashMap<Span, &str> = edits.iter().copied().collect();
    walk(root, &by_span)
}

/// The IRI-expansion flags (document-relative, `@vocab`) a use of `role`
/// may have been expanded with.
fn flags(role: UseRole) -> &'static [(bool, bool)] {
    match role {
        UseRole::Key => &[(false, true)],
        UseRole::Type => &[(true, true)],
        // A plain `@id`, or a value a term coerces to `@vocab`.
        UseRole::Id => &[(true, false), (true, true)],
    }
}

/// How use `u` (whose string reads `written`, in `ctx`) writes `new`: a
/// form that reads back as `new` there. `Err` when none does.
fn rewrite_use(
    ctx: Option<&ActiveContext>,
    written: &str,
    u: &Use,
    new: &str,
) -> Result<String, String> {
    let old = u.iri.as_deref().unwrap_or_default();
    let refused =
        || format!("<{new}> can't be written where <{old}> is used: it reads as another IRI there");
    let Some(ctx) = ctx else {
        return Err(format!("the context of a use of <{old}> is not known"));
    };
    let gives = |flags: &[(bool, bool)], c: &str| {
        flags
            .iter()
            .all(|&(d, v)| expand_iri(ctx, c, d, v).as_deref() == Some(new))
    };
    // The flags under which the use, as written, gives its IRI in `ctx`.
    let trusted: Vec<(bool, bool)> = flags(u.role)
        .iter()
        .copied()
        .filter(|&(d, v)| expand_iri(ctx, written, d, v).as_deref() == u.iri.as_deref())
        .collect();
    if trusted.is_empty() {
        // `ctx` is not the context the use was expanded in: the absolute
        // IRI, when it reads back under each flag the use may have had.
        let absolute = ctx.term(new).is_none() && gives(flags(u.role), new);
        return absolute.then(|| new.to_string()).ok_or_else(refused);
    }
    let forms = match u.kind {
        UseKind::Compact { prefix_len, .. } => {
            compact_forms(ctx, new, written.get(..prefix_len as usize))
        }
        UseKind::VocabRelative => {
            let mut f: Vec<String> = vocab_form(ctx, new).into_iter().collect();
            f.extend(compact_forms(ctx, new, None));
            f
        }
        UseKind::Relative => relative_forms(ctx.base(), new, written),
        _ => Vec::new(),
    };
    pick(ctx, new, forms, |c| gives(&trusted, c)).ok_or_else(refused)
}

/// The first of `forms`, then the absolute IRI, then a compact IRI, that
/// `gives` the new IRI and is not a term of `ctx`; `None` when none does.
fn pick(
    ctx: &ActiveContext,
    new: &str,
    forms: Vec<String>,
    gives: impl Fn(&str) -> bool,
) -> Option<String> {
    let ok = |c: &str| ctx.term(c).is_none() && gives(c);
    forms
        .into_iter()
        .chain([new.to_string()])
        .chain(compact_forms(ctx, new, None))
        .find(|c| ok(c))
}

/// `new` as compact IRIs with the prefix terms of `ctx`: `preferred` first,
/// then the longest prefix IRI.
fn compact_forms(ctx: &ActiveContext, new: &str, preferred: Option<&str>) -> Vec<String> {
    let mut prefixes: Vec<(&str, &str)> = ctx
        .terms()
        .filter(|(t, d)| d.prefix && !t.is_empty() && *t != "_" && !t.contains(':'))
        .filter_map(|(t, d)| {
            let iri = d.iri.as_deref()?;
            let suffix = new.strip_prefix(iri)?;
            (!iri.starts_with('@') && !suffix.starts_with("//")).then_some((t, iri))
        })
        .collect();
    prefixes.sort_by(|a, b| {
        (Some(b.0) == preferred, b.1.len(), a.0).cmp(&(Some(a.0) == preferred, a.1.len(), b.0))
    });
    prefixes
        .into_iter()
        .map(|(t, iri)| format!("{t}:{}", &new[iri.len()..]))
        .collect()
}

/// `new` relative to `@vocab`, if it is under it.
fn vocab_form(ctx: &ActiveContext, new: &str) -> Option<String> {
    let local = new.strip_prefix(ctx.vocab()?)?;
    (!local.is_empty()).then(|| local.to_string())
}

/// `new` relative to `base`: a fragment, or a path from the base's
/// directory (the fragment first when `written` is one).
fn relative_forms(base: Option<&str>, new: &str, written: &str) -> Vec<String> {
    let Some(base) = base else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let document = base.split('#').next().unwrap_or(base);
    if let Some(f) = new.strip_prefix(document).and_then(|r| r.strip_prefix('#')) {
        out.push(format!("#{f}"));
    }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    if let Some(dir) = path.rfind('/').map(|i| &path[..=i])
        && let Some(r) = new.strip_prefix(dir).filter(|r| !r.is_empty())
    {
        out.push(r.to_string());
    }
    if !written.starts_with('#') {
        out.reverse();
    }
    out
}

/// Whether definition `id` is the prefix of a compact IRI of the document,
/// in its data or in its contexts.
fn is_namespace(ix: &SourceIndex, id: DefId) -> bool {
    let compact = |u: &Use| matches!(u.kind, UseKind::Compact { .. });
    ix.uses_of(id).any(compact) || ix.context_strings.iter().any(|c| c.prefix == Some(id))
}

/// Whether `s` is a compact IRI with the prefix `name`.
fn prefixed(s: &str, name: &str) -> bool {
    compact_split(s).is_some_and(|(p, _)| p == name)
}

/// The edits for the uses of `old` through term definition `id`: its IRI,
/// rewritten where it is written, in the context where the definition is
/// in force ([`definition_context`]). A definition whose key is its IRI is
/// renamed too, at its key and its uses. `Err` when that cannot be done.
fn definition_edits(
    tree: &Tree,
    ix: &SourceIndex,
    id: DefId,
    new: &str,
    context_text: &mut dyn FnMut(&str) -> Option<Arc<str>>,
    edits: &mut Vec<Edit>,
) -> Result<(), String> {
    let text = tree.text;
    let d = ix.definition(id);
    let term = &d.term;
    let fail = |why: &str| {
        Err(format!(
            "<{new}> can't replace the IRI of the term '{term}': {why}"
        ))
    };
    let Some(old) = d.iri.as_deref() else {
        return Ok(());
    };
    let Some(ctx) = definition_context(ix, d) else {
        return fail("its context is not known");
    };
    match &d.origin {
        Origin::Remote(url) => {
            return fail(&format!(
                "it is defined by {url}, which is not in the workspace"
            ));
        }
        Origin::File(url) if d.iri_span.is_none() || term_is_iri(term) => {
            return fail(&format!(
                "its key in {url} is its IRI; rename the term there first"
            ));
        }
        _ => {}
    }
    // The text the definition is written in.
    let source: Arc<str> = match &d.origin {
        Origin::File(url) => match context_text(url) {
            Some(t) => t,
            None => return fail(&format!("{url} can't be read")),
        },
        _ => Arc::from(text),
    };
    // A prefix keeps its IRI: changing it would change its compact IRIs',
    // in the document or in the terms its context file writes with it.
    let file_writes_with_it = |(t, x): (&str, &TermDefinition)| {
        matches!(&d.origin, Origin::File(u) if x.source.as_deref() == Some(&**u))
            && (prefixed(t, term)
                || x.iri_span
                    .is_some_and(|s| prefixed(&value_at(&source, s), term)))
    };
    if is_namespace(ix, id) || ctx.terms().any(file_writes_with_it) {
        return fail("it is also the prefix of compact IRIs");
    }
    // A definition's IRI is expanded relative to `@vocab`, not the base.
    let gives = |c: &str, iri: &str| expand_iri(ctx, c, false, true).as_deref() == Some(iri);
    // A key that is an IRI (or a compact IRI, or has no `@id`) must expand
    // to the term's IRI: the term is renamed too, at its key and uses.
    let key_is_iri = d.iri_span.is_none() || term_is_iri(term);
    let mut out = Vec::new();
    if key_is_iri {
        let Some(written) = raw(text, d.key).filter(|w| *w == &**term) else {
            return fail("its key is written with escapes");
        };
        let Some(key) = definition_forms(ctx, written, new)
            .into_iter()
            .chain([new.to_string()])
            .find(|c| ctx.term(c).is_none() && gives(c, new))
        else {
            return fail("its key is its IRI, and no key for the new IRI is free");
        };
        let mut uses: Vec<Span> = ix.uses_of(id).map(|u| u.span).collect();
        // An `@id` that spells the key (ignored by JSON-LD) follows it.
        uses.extend(tree.root().and_then(|root| own_id(text, root, d.key)));
        if uses.iter().any(|&s| raw(text, s) != Some(written)) {
            return fail("a use is written with escapes");
        }
        for span in std::iter::once(d.key).chain(uses) {
            out.push(Edit {
                origin: Origin::Document,
                span,
                text: json::escape(&key),
            });
        }
    }
    if let Some(span) = d.iri_span {
        // As written, it still gives the old IRI (a context file may have
        // changed since the document was read).
        let written = value_at(&source, span);
        if !gives(&written, old) {
            return fail(
                "its definition no longer reads as the old IRI (has the context changed?)",
            );
        }
        let forms = definition_forms(ctx, &written, new);
        let Some(iri) = pick(ctx, new, forms, |c| gives(c, new)) else {
            return fail("no way of writing it reads as the new IRI in its context");
        };
        out.push(Edit {
            origin: d.origin.clone(),
            span,
            text: json::escape(&iri),
        });
    }
    edits.extend(out);
    Ok(())
}

/// The value of the member of `v` (at any depth) whose key is at `key`:
/// the body of the term definition with that key.
fn definition_body(v: &Json, key: Span) -> Option<&Json> {
    match &v.value {
        Value::Object(o) => o.members.iter().find_map(|m| {
            if m.key_inner == key {
                Some(&m.value)
            } else {
                definition_body(&m.value, key)
            }
        }),
        Value::Array(a) => a.items.iter().find_map(|i| definition_body(i, key)),
        _ => None,
    }
}

/// The `@id` of the term definition whose key is at `key`, when it spells
/// the key.
fn own_id(text: &str, root: &Json, key: Span) -> Option<Span> {
    let id = definition_body(root, key)?.as_object()?.get("@id")?;
    let term = text.get(key.start as usize..key.end as usize)?;
    (id.value.as_str()? == term).then_some(id.value.inner)
}

/// A term that must expand to its own IRI: one with a `/`, or a `:`
/// neither first nor last (JSON-LD 1.1 Create Term Definition, 14.2).
fn term_is_iri(term: &str) -> bool {
    term.contains('/')
        || term
            .char_indices()
            .any(|(i, c)| c == ':' && i > 0 && i + 1 < term.len())
}

/// The forms of `new` for a definition's IRI written `written`: compact
/// with the same prefix, `@vocab`-relative for a word, else none (absolute).
fn definition_forms(ctx: &ActiveContext, written: &str, new: &str) -> Vec<String> {
    match compact_split(written) {
        Some((p, _)) if ctx.term(p).is_some_and(|d| d.prefix) => compact_forms(ctx, new, Some(p)),
        _ if written.contains(':') => Vec::new(),
        _ => {
            let mut f: Vec<String> = vocab_form(ctx, new).into_iter().collect();
            f.extend(compact_forms(ctx, new, None));
            f
        }
    }
}

// ---- terms ----

/// Why `name` cannot be a term's new name, if it cannot.
pub(crate) fn check_term_name(name: &str) -> Result<(), String> {
    let bad = name.is_empty()
        || name.starts_with('@')
        || name.contains(|c: char| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | ':' | '/')
        });
    if bad {
        Err(format!(
            "'{name}' is not a valid term: it must not be empty, start with '@', or contain whitespace, quotes, backslashes, a colon or a slash"
        ))
    } else {
        Ok(())
    }
}

/// Why definition `d` cannot be renamed as a term, if it cannot: its key is
/// its IRI (it has no `@id`), so another key would be another IRI.
pub(crate) fn check_renamable(d: &Definition) -> Result<(), String> {
    match d.iri_span {
        Some(_) => Ok(()),
        None => Err(format!(
            "'{}' has no @id: its key is its IRI, so renaming it would change the IRI; rename the IRI instead",
            d.term
        )),
    }
}

/// A term (or keyword alias) being renamed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TermRename<'a> {
    pub(crate) term: &'a str,
    pub(crate) new: &'a str,
    /// The term is a prefix: compact IRIs written with it are renamed too.
    pub(crate) prefix: bool,
}

/// The term definition `d` of `ix` is, as the active contexts hold it.
pub(crate) fn term_definition<'i>(
    ix: &'i SourceIndex,
    d: &Definition,
) -> Option<&'i TermDefinition> {
    in_force(ix, d).map(|(_, t)| t)
}

/// The active context of the first object of the document, outer before
/// inner, in which definition `d` is in force: the context it was read in
/// with what its own context defines, and nothing an object inside adds.
fn definition_context<'i>(ix: &'i SourceIndex, d: &Definition) -> Option<&'i ActiveContext> {
    in_force(ix, d).map(|(ctx, _)| ctx)
}

fn in_force<'i>(
    ix: &'i SourceIndex,
    d: &Definition,
) -> Option<(&'i ActiveContext, &'i TermDefinition)> {
    ix.scopes().iter().find_map(|s| {
        #[cfg(test)]
        WALKED.with(|w| w.set(w.get() + 1));
        let ctx = ix.context(s);
        let t = ctx.term(&d.term)?;
        let same_origin = match &d.origin {
            Origin::Document => t.source.is_none(),
            Origin::File(u) | Origin::Remote(u) => t.source.as_deref() == Some(&**u),
        };
        (same_origin && t.span == Some(d.key)).then_some((ctx, t))
    })
}

/// Where the keys of the contexts of `ix`'s document start that are
/// compact IRIs with the prefix `id`: each defines a term written with the
/// prefix, and a use of that term is written with it too.
pub(crate) fn keys_with_prefix(ix: &SourceIndex, id: DefId) -> FxHashSet<u32> {
    (ix.context_strings.iter())
        .filter(|c| !c.role.names_a_term() && c.prefix == Some(id))
        .map(|c| c.span.start)
        .collect()
}

/// The edits renaming `r` in one text: the definition's key at `key` (when
/// the text holds it), the uses of definition `id` of the text's index
/// `ix`, and what the text's contexts write with the term. For a prefix,
/// also the uses of the terms whose key is a compact IRI written with it:
/// a key of this text's contexts ([`keys_with_prefix`]), or a definition
/// of another text that `elsewhere` says is one. A same-named prefix of
/// another context is another prefix. `Err` when the rename would change
/// the meaning of the text: the new name is already a term or used, or the
/// contexts write the term where another definition of it may be meant.
pub(crate) fn term_edits(
    r: &TermRename,
    text: &str,
    ix: &SourceIndex,
    id: Option<DefId>,
    elsewhere: &dyn Fn(&Definition) -> bool,
    key: Option<Span>,
) -> Result<Vec<(Span, String)>, String> {
    let tree = Tree::new(text);
    let mut edits: Vec<(Span, String)> = Vec::new();
    let changed = |what: &str| format!("'{}' is written differently {what}", r.term);
    let new = r.new.to_string();
    if r.new == "_" && (r.prefix || id.is_some_and(|id| is_namespace(ix, id))) {
        return Err(format!(
            "'_' can't name the prefix '{}': `_:` starts a blank node identifier",
            r.term
        ));
    }
    let prefix_part = |span: Span| Span::new(span.start, span.start + r.term.len() as u32);
    if let Some(key) = key {
        if raw(text, key) != Some(r.term) {
            return Err(changed("at its definition (has the file changed?)"));
        }
        edits.push((key, new.clone()));
    }
    // The new name is not a term or a use already.
    let taken = |s: &str| s == r.new || prefixed(s, r.new);
    if ix.definitions.iter().any(|d| &*d.term == r.new)
        || ix
            .scopes()
            .iter()
            .any(|s| ix.context(s).term(r.new).is_some())
    {
        return Err(format!("'{}' is already a term here", r.new));
    }
    if ix.uses.iter().any(|u| taken(&value_at(text, u.span))) {
        return Err(format!("'{}' is already used in this document", r.new));
    }
    // The terms of this text written with the prefix, by their keys.
    let keys = match id {
        Some(id) if r.prefix => keys_with_prefix(ix, id),
        _ => FxHashSet::default(),
    };
    let with_prefix = |d: &Definition| {
        r.prefix && (d.origin == Origin::Document && keys.contains(&d.key.start) || elsewhere(d))
    };
    for u in &ix.uses {
        let written = raw(text, u.span);
        match u.kind {
            UseKind::Term { definition } | UseKind::Alias { definition }
                if Some(definition) == id =>
            {
                if written != Some(r.term) {
                    return Err(changed("in a use"));
                }
                edits.push((u.span, new.clone()));
            }
            UseKind::Compact { prefix, .. } if Some(prefix) == id => {
                if !written.is_some_and(|w| prefixed(w, r.term)) {
                    return Err(changed("in a compact IRI"));
                }
                edits.push((prefix_part(u.span), new.clone()));
            }
            // A use of a compact-IRI term (`"ex:knows"` defined as a
            // key) whose key is written with this prefix.
            UseKind::Term { definition } | UseKind::Alias { definition }
                if with_prefix(ix.definition(definition)) =>
            {
                if !written.is_some_and(|w| prefixed(w, r.term)) {
                    return Err(changed("in a use"));
                }
                edits.push((prefix_part(u.span), new.clone()));
            }
            _ => {}
        }
    }
    // What the contexts write with the term, in the scopes that name this
    // definition.
    for span in context_refs(r, text, &ix.context_strings, id)? {
        edits.push((span, new.clone()));
    }
    if let (Some(key), Some(root)) = (key, tree.root()) {
        let copies = copies(text, root, key, &edits);
        edits.extend(copies);
    }
    edits.sort_by_key(|(s, _)| (s.start, s.end));
    edits.dedup_by_key(|(s, _)| *s);
    let renames: Vec<(Span, &str)> = edits.iter().map(|(s, t)| (*s, t.as_str())).collect();
    if let Some(root) = tree.root() {
        check_duplicate_keys(root, &renames)?;
    }
    Ok(edits)
}

/// `edits`, as the identical copies of a term definition need them. In an
/// array of contexts, a protected term may be defined again only by an
/// equal definition; a rename inside one (of a term of its scoped context,
/// whose key is at `key`) must then be made in each. A copy is a member of
/// another context of the array with the same key and the same text; an
/// edit inside the definition is repeated at the same place in the copy.
fn copies(text: &str, root: &Json, key: Span, edits: &[(Span, String)]) -> Vec<(Span, String)> {
    let inside = |outer: Span, s: Span| outer.start <= s.start && s.end <= outer.end;
    let at = |s: Span| text.get(s.start as usize..s.end as usize);
    let mut out = Vec::new();
    // Down from the root to the key; `contexts`: the value of `@context`.
    let (mut v, mut contexts) = (root, false);
    loop {
        match &v.value {
            Value::Object(o) => {
                let Some(m) = o.members.iter().find(|m| inside(m.value.span, key)) else {
                    break;
                };
                (v, contexts) = (&m.value, &*m.key == "@context");
            }
            Value::Array(a) => {
                let Some(item) = a.items.iter().find(|i| inside(i.span, key)) else {
                    break;
                };
                let definition = (item.as_object().filter(|_| contexts))
                    .and_then(|c| c.members.iter().find(|m| inside(m.value.span, key)));
                if let Some(m) = definition {
                    let others = a.items.iter().filter(|i| i.span != item.span);
                    for copy in others
                        .filter_map(|i| i.as_object())
                        .flat_map(|c| &c.members)
                        .filter(|c| c.key == m.key && at(c.value.span) == at(m.value.span))
                    {
                        let moved = |s: Span| {
                            let to = |o: u32| o - m.value.span.start + copy.value.span.start;
                            Span::new(to(s.start), to(s.end))
                        };
                        let here = edits.iter().filter(|(s, _)| inside(m.value.span, *s));
                        out.extend(here.map(|(s, t)| (moved(*s), t.clone())));
                    }
                }
                (v, contexts) = (item, false);
            }
            _ => break,
        }
    }
    out
}

/// The places the contexts of a text write the term `r`, among the
/// processed context `strings` of the text: as an IRI (a term definition's
/// string, `@id`, `@reverse`, `@type`, `@index`, `@nest` or `@vocab`) or,
/// for a prefix, at the start of a compact IRI (there, or as a key), where
/// they name the definition `id`. A same-named term of another context, or
/// of the same context in another place of the array, is not this one and
/// stays as it is. Strings are compared as JSON reads them; a string that
/// is the term is written again whole, and a prefix to where its escapes
/// end. `Err` when a string reads as the new name or with it as a prefix.
fn context_refs(
    r: &TermRename,
    text: &str,
    strings: &[ContextString],
    id: Option<DefId>,
) -> Result<Vec<Span>, String> {
    let (term, new) = (r.term, r.new);
    let mut refs = Vec::new();
    for c in strings {
        let Some(raw) = text.get(c.span.start as usize..c.span.end as usize) else {
            continue;
        };
        let s = json::value(raw);
        let after = |name: &str| compact_split(&s).filter(|(p, _)| *p == name);
        // A term of that name is defined here, the one renamed or not.
        if !c.role.names_a_term() && s == term {
            continue;
        }
        if s == new || after(new).is_some() {
            return Err(format!("'{new}' is already used in a context"));
        }
        let Some(id) = id else { continue };
        if c.role.names_a_term() && c.term == Some(id) {
            refs.push(c.span);
        } else if r.prefix && c.prefix == Some(id) && after(term).is_some() {
            let Some(end) = json::source_offset(raw, term.len()) else {
                return Err(format!(
                    "'{term}' is written with escapes in a context; rename it by hand"
                ));
            };
            refs.push(Span::new(c.span.start, c.span.start + end as u32));
        }
    }
    Ok(refs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsonld::{NoNetwork, parse_document};
    use crate::syntax::{GraphName, Node, Severity};
    use oxrdf::dataset::CanonicalizationAlgorithm;
    use oxrdf::{
        BlankNode, Dataset, GraphName as G, Literal, NamedNode, NamedOrBlankNode, Quad, Term,
    };

    const BASE: &str = "file:///ws/doc.jsonld";
    const CTX_URL: &str = "file:///ws/people.context.jsonld";

    include!("../../tests/support/corpus.rs");

    // ---- the graph check ----

    /// The toRdf of `text` as a dataset with canonical blank nodes, each
    /// IRI `old` written `new` (`map`).
    fn graph(text: &str, base: &str, loader: &NoNetwork, map: Option<(&str, &str)>) -> Dataset {
        let parsed = parse_document(text, Some(base), loader).parsed;
        let errors: Vec<_> = parsed
            .errors
            .iter()
            .filter(|e| e.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{errors:?}\n{text}");
        let iri = |i: &str| {
            let i = match map {
                Some((old, new)) if i == old => new,
                _ => i,
            };
            NamedNode::new_unchecked(i)
        };
        let blank = |b: u32| BlankNode::new_unchecked(format!("b{b}"));
        let term = |n: &Node| -> Term {
            match n {
                Node::Iri(i) => iri(i.as_str()).into(),
                Node::Blank(b) => blank(b.0).into(),
                Node::Literal {
                    value,
                    datatype,
                    lang: Some(l),
                    ..
                } => {
                    let _ = datatype;
                    Literal::new_language_tagged_literal_unchecked(&**value, l.as_str()).into()
                }
                Node::Literal {
                    value, datatype, ..
                } => Literal::new_typed_literal(&**value, iri(datatype.as_str())).into(),
                Node::Triple(_) => panic!("JSON-LD has no triple terms"),
            }
        };
        let subject = |n: &Node| -> NamedOrBlankNode {
            match term(n) {
                Term::NamedNode(n) => n.into(),
                Term::BlankNode(b) => b.into(),
                t => panic!("not a subject: {t}"),
            }
        };
        let mut d: Dataset = parsed
            .triples
            .iter()
            .map(|t| {
                let g = match t.graph {
                    None => G::DefaultGraph,
                    Some(GraphName::Iri(i)) => iri(i.as_str()).into(),
                    Some(GraphName::Blank(b)) => blank(b.0).into(),
                };
                Quad::new(subject(&t.s), iri(t.p.as_str()), term(&t.o), g)
            })
            .collect();
        d.canonicalize(CanonicalizationAlgorithm::Unstable);
        d
    }

    /// Checks that `after` (read with `after_loader`) has the graph of
    /// `before` with IRI `old` renamed `new` (`map`), and nothing else
    /// changed.
    fn same_graph(
        before: &str,
        after: &str,
        base: &str,
        loaders: (&NoNetwork, &NoNetwork),
        map: Option<(&str, &str)>,
    ) -> Result<(), String> {
        let want = graph(before, base, loaders.0, map);
        assert!(!want.is_empty(), "no triples in\n{before}");
        let got = graph(after, base, loaders.1, None);
        if want == got {
            return Ok(());
        }
        let only =
            |a: &Dataset, b: &Dataset| a.iter().find(|q| !b.contains(*q)).map(|q| q.to_string());
        Err(format!(
            "graphs differ ({} quads expected, {} got); expected only: {:?}; got only: {:?}\n--- after:\n{after}",
            want.len(),
            got.len(),
            only(&want, &got),
            only(&got, &want),
        ))
    }

    /// `text` with `edits` applied.
    fn apply(text: &str, edits: impl IntoIterator<Item = (Span, String)>) -> String {
        let mut edits: Vec<_> = edits.into_iter().collect();
        edits.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
        let mut out = text.to_string();
        for (s, t) in edits {
            out.replace_range(s.start as usize..s.end as usize, &t);
        }
        out
    }

    /// Renames IRI `old` to `new` in `text` (and the context file `ctx`);
    /// checks the graph; returns the new document and context file texts.
    fn rename_iri(text: &str, ctx: &str, old: &str, new: &str) -> (String, String) {
        let loader = NoNetwork::default().with(CTX_URL, ctx);
        let ix = parse_document(text, Some(BASE), &loader).index;
        let ctx_text: Arc<str> = Arc::from(ctx);
        let edits = iri_edits(text, &ix, old, new, &mut |url| {
            (url == CTX_URL).then(|| ctx_text.clone())
        })
        .unwrap_or_else(|e| panic!("{old} -> {new}: {e}"));
        let (mut doc, mut file) = (Vec::new(), Vec::new());
        for e in edits {
            match e.origin {
                Origin::Document => doc.push((e.span, e.text)),
                Origin::File(u) if &*u == CTX_URL => file.push((e.span, e.text)),
                o => panic!("edit in {o:?}"),
            }
        }
        let (after, ctx_after) = (apply(text, doc), apply(ctx, file));
        let after_loader = NoNetwork::default().with(CTX_URL, ctx_after.as_str());
        same_graph(
            text,
            &after,
            BASE,
            (&loader, &after_loader),
            Some((old, new)),
        )
        .unwrap_or_else(|e| panic!("{old} -> {new}: {e}"));
        (after, ctx_after)
    }

    /// Renames the term defined (or used) at the first `"<at>"` of `text`
    /// to `new`, in this document; checks the graph is the same.
    fn rename_term(text: &str, at: &str, new: &str) -> Result<String, String> {
        let loader = NoNetwork::default().with(CTX_URL, CTX);
        let ix = parse_document(text, Some(BASE), &loader).index;
        let offset = text.find(&format!("\"{at}\"")).unwrap() as u32 + 1;
        let id = ix
            .definition_at(offset)
            .or_else(|| ix.use_at(offset).and_then(Use::definition))
            .expect("a term");
        let d = ix.definition(id);
        check_term_name(new)?;
        check_renamable(d)?;
        let r = TermRename {
            term: &d.term,
            new,
            prefix: term_definition(&ix, d).is_some_and(|t| t.prefix),
        };
        let edits = term_edits(&r, text, &ix, Some(id), &|_| false, Some(d.key))?;
        let after = apply(text, edits);
        same_graph(text, &after, BASE, (&loader, &loader), None).unwrap_or_else(|e| panic!("{e}"));
        Ok(after)
    }

    const CTX: &str = r#"{"@context": {"ex": "https://ex.example/", "nickname": "ex:nickname", "homepage": {"@id": "https://ex.example/homepage", "@type": "@id"}}}"#;

    const DOC: &str = r##"{
  "@context": [
    "people.context.jsonld",
    {
      "@vocab": "https://ex.example/",
      "@base": "https://data.example/people/",
      "foaf": "http://xmlns.com/foaf/0.1/",
      "name": "foaf:name",
      "knows": {"@id": "http://xmlns.com/foaf/0.1/knows", "@type": "@id"},
      "colleague": {"@id": "ex:colleague", "@type": "@vocab"},
      "id": "@id"
    }
  ],
  "@graph": [
    {"id": "ann", "@type": "Person", "name": "Ann", "knows": "bob", "nickname": "Annie",
     "foaf:age": 41, "ex:weight": 3, "https://ex.example/colour": "red", "colleague": "Person"},
    {"@id": "#bob", "@type": "foaf:Person", "foaf:name": "Bob", "homepage": "https://ex.example/bob"},
    {"@id": "https://ex.example/Person", "http://www.w3.org/2000/01/rdf-schema#label": "Person"}
  ]
}"##;

    #[test]
    fn a_vocab_relative_iri_stays_relative_or_becomes_compact_or_absolute() {
        let person = "https://ex.example/Person";
        // Still under @vocab: relative; the @id and the vocab-coerced value
        // keep their own forms.
        let (after, _) = rename_iri(DOC, CTX, person, "https://ex.example/Human");
        assert!(after.contains(r#""@type": "Human""#), "{after}");
        assert!(after.contains(r#""colleague": "Human""#), "{after}");
        assert!(
            after.contains(r#""@id": "https://ex.example/Human""#),
            "{after}"
        );
        // Out of @vocab, under a prefix: compact.
        let (after, _) = rename_iri(DOC, CTX, person, "http://xmlns.com/foaf/0.1/Human");
        assert!(after.contains(r#""@type": "foaf:Human""#), "{after}");
        assert!(after.contains(r#""colleague": "foaf:Human""#), "{after}");
        // Under neither: absolute, without angle brackets.
        let (after, _) = rename_iri(DOC, CTX, person, "http://other.example/Human");
        assert!(
            after.contains(r#""@type": "http://other.example/Human""#),
            "{after}"
        );
        assert!(!after.contains('<'), "{after}");
        // A word that is a term is not written relative.
        let (after, _) = rename_iri(DOC, CTX, person, "https://ex.example/knows");
        assert!(after.contains(r#""@type": "ex:knows""#), "{after}");
    }

    #[test]
    fn compact_and_absolute_iris_keep_their_form() {
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "https://ex.example/weight",
            "https://ex.example/mass",
        );
        assert!(after.contains(r#""ex:mass": 3"#), "{after}");
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "http://xmlns.com/foaf/0.1/age",
            "https://ex.example/years",
        );
        assert!(after.contains(r#""ex:years": 41"#), "{after}");
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "http://xmlns.com/foaf/0.1/age",
            "http://other.example/age",
        );
        assert!(
            after.contains(r#""http://other.example/age": 41"#),
            "{after}"
        );
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "https://ex.example/colour",
            "https://ex.example/color",
        );
        assert!(
            after.contains(r#""https://ex.example/color": "red""#),
            "{after}"
        );
    }

    #[test]
    fn a_relative_id_stays_relative_to_the_base_while_it_can() {
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "https://data.example/people/ann",
            "https://data.example/people/anne",
        );
        assert!(after.contains(r#""id": "anne""#), "{after}");
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "https://data.example/people/bob",
            "https://data.example/people/robert",
        );
        assert!(after.contains(r#""knows": "robert""#), "{after}");
        assert!(after.contains(r##""@id": "#bob""##), "{after}");
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "https://data.example/people/#bob",
            "https://data.example/people/#robert",
        );
        assert!(after.contains(r##""@id": "#robert""##), "{after}");
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "https://data.example/people/ann",
            "https://elsewhere.example/ann",
        );
        assert!(
            after.contains(r#""id": "https://elsewhere.example/ann""#),
            "{after}"
        );
    }

    #[test]
    fn a_use_through_a_term_rewrites_the_definition_once_and_keeps_the_keys() {
        // Compact in the definition, two uses.
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "http://xmlns.com/foaf/0.1/name",
            "http://xmlns.com/foaf/0.1/fullName",
        );
        assert!(after.contains(r#""name": "foaf:fullName""#), "{after}");
        assert!(after.contains(r#""name": "Ann""#), "{after}");
        assert!(after.contains(r#""foaf:fullName": "Bob""#), "{after}");
        // Absolute in the definition.
        let (after, _) = rename_iri(
            DOC,
            CTX,
            "http://xmlns.com/foaf/0.1/knows",
            "http://xmlns.com/foaf/0.1/met",
        );
        assert!(
            after.contains(r#""@id": "http://xmlns.com/foaf/0.1/met""#),
            "{after}"
        );
        assert!(after.contains(r#""knows": "bob""#), "{after}");
        // In the workspace context file.
        let (after, ctx) = rename_iri(
            DOC,
            CTX,
            "https://ex.example/nickname",
            "https://ex.example/alias",
        );
        assert_eq!(after, DOC);
        assert!(ctx.contains(r#""nickname": "ex:alias""#), "{ctx}");
        let (_, ctx) = rename_iri(
            DOC,
            CTX,
            "https://ex.example/homepage",
            "http://xmlns.com/foaf/0.1/homepage",
        );
        assert!(
            ctx.contains(r#""@id": "http://xmlns.com/foaf/0.1/homepage""#),
            "{ctx}"
        );
    }

    #[test]
    fn a_term_whose_key_is_its_iri_is_renamed_with_its_uses() {
        let text = r#"{"@context": {"ex": "https://ex.example/", "ex:knows": {"@type": "@id"}},
  "@id": "ex:a", "ex:knows": "ex:b"}"#;
        let (after, _) = rename_iri(
            text,
            CTX,
            "https://ex.example/knows",
            "https://ex.example/met",
        );
        assert!(after.contains(r#""ex:met": {"@type": "@id"}"#), "{after}");
        assert!(after.contains(r#""ex:met": "ex:b""#), "{after}");
    }

    #[test]
    fn renaming_a_term_changes_only_the_term() {
        let after = rename_term(DOC, "name", "fullName").unwrap();
        assert_eq!(after, DOC.replace(r#""name":"#, r#""fullName":"#));
        let after = rename_term(DOC, "id", "ident").unwrap();
        assert_eq!(after, DOC.replace(r#""id":"#, r#""ident":"#));
        // A prefix: its compact IRIs, in uses and in the context, too.
        let after = rename_term(DOC, "foaf", "f").unwrap();
        assert!(
            after.contains(r#""f": "http://xmlns.com/foaf/0.1/""#),
            "{after}"
        );
        assert!(after.contains(r#""name": "f:name""#), "{after}");
        assert!(after.contains(r#""f:age": 41"#), "{after}");
        assert!(after.contains(r#""@type": "f:Person""#), "{after}");
        assert!(!after.contains("\"foaf"), "{after}");
        let text = r#"{"@context": {"@vocab": "ex:", "ex": "https://ex.example/", "ex:knows": {"@type": "ex:T"}},
  "@id": "ex:a", "ex:knows": "x", "p": 1}"#;
        let after = rename_term(text, "ex", "e").unwrap();
        assert_eq!(after, text.replace("\"ex", "\"e"));
    }

    #[test]
    fn renaming_a_term_is_refused_where_it_would_change_the_graph() {
        for bad in ["", "@x", "a b", "a:b", "a/b", "a\"b"] {
            assert!(rename_term(DOC, "name", bad).is_err(), "{bad:?}");
        }
        // Already a term, here or in the context file; already used.
        assert!(rename_term(DOC, "name", "knows").is_err());
        assert!(rename_term(DOC, "name", "nickname").is_err());
        assert!(rename_term(DOC, "name", "Person").is_err());
        assert!(rename_term(DOC, "foaf", "ex").is_err());
        // A term whose key is its IRI.
        let text =
            r#"{"@context": {"@vocab": "https://ex.example/", "p": {"@type": "@id"}}, "p": "x"}"#;
        assert!(rename_term(text, "p", "q").is_err());
    }

    /// The `@index` definitions of a document are found without a scan of
    /// its scopes for each imported term: with terms of a scoped context in
    /// force only in the last object, and no index map, nothing is read for
    /// them (counted, not timed; the scan read every scope per term).
    #[test]
    fn index_definitions_need_no_scan_per_imported_term() {
        fn steps(n: usize) -> usize {
            let url = "file:///ws/big.context.jsonld";
            let terms: Vec<String> = (0..n)
                .map(|i| format!(r#""t{i}": "http://example.org/t{i}""#))
                .collect();
            let ctx = format!(
                r#"{{"@context": {{"@version": 1.1, "wrap": {{"@id": "http://example.org/wrap", "@context": {{{}}}}}}}}}"#,
                terms.join(", ")
            );
            let plain: Vec<String> = (0..n)
                .map(|i| format!(r#"{{"@id": "http://example.org/s{i}"}}"#))
                .collect();
            let uses: Vec<String> = (0..n).map(|i| format!(r#""t{i}": 1"#)).collect();
            let text = format!(
                r#"{{"@context": "{url}", "@graph": [{}, {{"@id": "http://example.org/w", "wrap": {{{}}}}}]}}"#,
                plain.join(", "),
                uses.join(", ")
            );
            let loader = NoNetwork::default().with(url, ctx.as_str());
            let ix = parse_document(&text, Some(BASE), &loader).index;
            WALKED.with(|w| w.set(0));
            assert!(index_definitions(&ix, "http://example.org/none").is_empty());
            WALKED.with(|w| w.get())
        }
        let (small, large) = (steps(1000), steps(2000));
        eprintln!("@index definitions: 1000 terms took {small} steps, 2000 took {large}");
        assert_eq!((small, large), (0, 0), "index maps and scopes read");
    }

    /// `_:x` is a blank node identifier: a prefix renamed to `_` would
    /// turn every compact IRI written with it into one.
    #[test]
    fn underscore_is_no_prefix_name() {
        let text = r#"{"@context": {"ex": "http://a/", "name": "http://a/name"}, "@id": "ex:s", "ex:p": 1, "name": 2}"#;
        let e = rename_term(text, "ex", "_").unwrap_err();
        assert!(e.contains("'_'"), "{e}");
        // A term that is no prefix may have the name.
        let after = rename_term(text, "name", "_").unwrap();
        assert_eq!(after, text.replace("\"name\"", "\"_\""));
    }

    #[test]
    fn a_term_defined_again_in_an_inner_scope_keeps_its_inner_references() {
        // The inner `ex` is another definition: what its context writes with
        // it is not renamed with the outer one.
        let text = r#"{"@context": {"ex": "https://ex.example/", "p": "ex:p"},
  "ex:q": {"@context": {"ex": "https://other.example/", "r": "ex:r"}, "r": 1}, "p": 2}"#;
        let after = rename_term(text, "ex", "e").unwrap();
        assert_eq!(
            after,
            r#"{"@context": {"e": "https://ex.example/", "p": "e:p"},
  "e:q": {"@context": {"ex": "https://other.example/", "r": "ex:r"}, "r": 1}, "p": 2}"#
        );
        // And the inner one, renamed, leaves the outer references.
        let after = rename_term(text, "r", "r2").unwrap();
        assert!(after.contains(r#""r2": "ex:r""#), "{after}");
        // A term referred to by a context written before it is defined
        // (a later object of the array) is not that term.
        let text = r#"{"@context": [{"b": "http://ex.org/a"}, {"a": "http://ex.org/x"}], "@id": "http://ex.org/s", "b": 1, "a": 2}"#;
        let after = rename_term(text, "a", "c").unwrap();
        assert_eq!(after, text.replace("\"a\"", "\"c\""));
        // Two objects of the same array: each reference names the definition
        // in force where it is written.
        let text = r#"{"@context": [{"a": "http://ex.org/a1", "u": "a"}, {"a": "http://ex.org/a2", "v": "a"}], "@id": "http://ex.org/s", "u": 1}"#;
        let after = rename_term(text, "u", "u2").unwrap();
        assert_eq!(after, text.replace("\"u\"", "\"u2\""));
    }

    #[test]
    fn a_context_in_a_json_literal_is_not_renamed() {
        // The literal's `@context` is data: the term `ex` there is not the
        // document's, and the rename must leave it as it is (the graph check
        // in `rename_term` would catch a change to the literal).
        let text = r#"{"@context": {"ex": "https://ex.example/", "j": {"@id": "ex:j", "@type": "@json"}},
  "@id": "ex:a", "j": {"@context": {"ex": "https://not.example/", "q": "ex:q"}, "ex:k": 1}}"#;
        let after = rename_term(text, "ex", "e").unwrap();
        assert_eq!(
            after,
            r#"{"@context": {"e": "https://ex.example/", "j": {"@id": "e:j", "@type": "@json"}},
  "@id": "e:a", "j": {"@context": {"ex": "https://not.example/", "q": "ex:q"}, "ex:k": 1}}"#
        );
        // Also when the literal is a value object.
        let text = r#"{"@context": {"ex": "https://ex.example/"}, "@id": "ex:a",
  "ex:j": {"@type": "@json", "@value": {"@context": {"q": "ex:q"}, "ex:k": "ex:v"}}}"#;
        let after = rename_term(text, "ex", "e").unwrap();
        assert!(
            after.contains(r#""@context": {"q": "ex:q"}, "ex:k": "ex:v""#),
            "{after}"
        );
        assert!(
            after.contains(r#""e:j""#) && after.contains(r#""@id": "e:a""#),
            "{after}"
        );
    }

    #[test]
    fn a_document_context_naming_a_term_of_a_context_file_follows_its_rename() {
        // The URL in the array defines `nickname`; the object after it
        // writes it, and a context nested in a term of that object defines a
        // `nickname` of its own, which is not the file's.
        let text = r#"{"@context": ["people.context.jsonld", {"nick": "nickname", "t": {"@id": "ex:t", "@context": {"nickname": "ex:other", "again": "nickname"}}}], "@id": "https://ex.example/a", "nick": "x"}"#;
        let loader = NoNetwork::default().with(CTX_URL, CTX);
        let ix = parse_document(text, Some(BASE), &loader).index;
        let id = DefId(
            ix.definitions
                .iter()
                .position(|d| matches!(&d.origin, Origin::File(_)) && &*d.term == "nickname")
                .unwrap() as u32,
        );
        let r = TermRename {
            term: "nickname",
            new: "alias",
            prefix: false,
        };
        let edits = term_edits(&r, text, &ix, Some(id), &|_| false, None).unwrap();
        // The first `"nickname"` only; the nested context has its own.
        let first = text.find("\"nickname\"").unwrap() as u32 + 1;
        assert_eq!(edits, [(Span::new(first, first + 8), "alias".to_string())]);
    }

    #[test]
    fn a_context_file_is_renamed_through_its_own_scopes() {
        // `term_edits` on the text of a workspace context file.
        let file = r#"{"@context": {"ex": "https://ex.example/", "p": "ex:p", "t": {"@id": "ex:t", "@context": {"ex": "https://in.example/", "q": "ex:q"}}}}"#;
        let ix = parse_document(file, Some(CTX_URL), &NoNetwork::default()).index;
        let key = Span::new(
            file.find("\"ex\"").unwrap() as u32 + 1,
            file.find("\"ex\"").unwrap() as u32 + 3,
        );
        let r = TermRename {
            term: "ex",
            new: "e",
            prefix: true,
        };
        let id = ix.definition_at(key.start);
        let edits = term_edits(&r, file, &ix, id, &|_| false, Some(key)).unwrap();
        let after = apply(file, edits);
        assert_eq!(
            after,
            file.replacen("\"ex\"", "\"e\"", 1)
                .replacen("ex:p", "e:p", 1)
                .replacen("\"ex:t\"", "\"e:t\"", 1)
        );
        assert!(ix.definitions.len() >= 3);
    }

    #[test]
    fn a_rename_parses_the_text_once() {
        use crate::jsonld::json::parses::during;
        let loader = NoNetwork::default().with(CTX_URL, CTX);
        // A term of the document, with its uses and what its contexts write.
        let ix = parse_document(DOC, Some(BASE), &loader).index;
        let offset = DOC.find("\"foaf\"").unwrap() as u32 + 1;
        let id = ix.definition_at(offset).unwrap();
        let d = ix.definition(id);
        let r = TermRename {
            term: "foaf",
            new: "f",
            prefix: true,
        };
        let (edits, parses) =
            during(|| term_edits(&r, DOC, &ix, Some(id), &|_| false, Some(d.key)));
        assert!(edits.unwrap().len() > 3);
        assert_eq!(parses, 1);
        // A workspace context file, with its own index.
        let file = r#"{"@context": {"ex": "https://ex.example/", "p": "ex:p"}}"#;
        let key = Span::new(15, 17);
        let ix = parse_document(file, Some(CTX_URL), &loader).index;
        let id = ix.definition_at(key.start);
        let r = TermRename {
            term: "ex",
            new: "e",
            prefix: true,
        };
        let (edits, parses) = during(|| term_edits(&r, file, &ix, id, &|_| false, Some(key)));
        assert_eq!(edits.unwrap().len(), 2);
        assert_eq!(parses, 1);
        // An IRI whose uses go through a term whose key is its IRI (the
        // `@id` of the definition and the duplicate-key check read the tree).
        let text = r#"{"@context": {"ex": "https://ex.example/", "ex:knows": {"@type": "@id"}},
  "@id": "ex:a", "ex:knows": "ex:b"}"#;
        let ix = parse_document(text, Some(BASE), &loader).index;
        let (edits, parses) = during(|| {
            iri_edits(
                text,
                &ix,
                "https://ex.example/knows",
                "https://ex.example/met",
                &mut |_| None,
            )
        });
        assert_eq!(edits.unwrap().len(), 2);
        assert_eq!(parses, 1);
        // The text is parsed only when something reads it.
        let tree = Tree::new(DOC);
        assert!(tree.root.get().is_none());
        let (_, parses) = during(|| tree.root().map(|_| tree.root()));
        assert_eq!(parses, 1);
    }

    /// `iri_edits` of `text` (a remote context at `REMOTE`).
    fn try_rename_iri(text: &str, old: &str, new: &str) -> Result<Vec<Edit>, String> {
        let loader = NoNetwork::default().with(CTX_URL, CTX).with(
            "https://remote.example/ctx",
            r#"{"@context": {"@version": 1.1, "far": "https://far.example/far", "xsd": "http://www.w3.org/2001/XMLSchema#",
  "by": {"@id": "https://far.example/by", "@container": "@index", "@index": "https://far.example/role"}}}"#,
        );
        let ix = parse_document(text, Some(BASE), &loader).index;
        iri_edits(text, &ix, old, new, &mut |_| None)
    }

    #[test]
    fn an_iri_rename_that_cannot_reach_every_use_is_refused() {
        // Through a term of a remote context.
        let text = r#"{"@context": "https://remote.example/ctx", "@id": "https://ex.example/a", "far": 1}"#;
        let e = try_rename_iri(text, "https://far.example/far", "https://far.example/near")
            .unwrap_err();
        assert!(e.contains("https://remote.example/ctx"), "{e}");
        // The property of the nodes of a map, the `@index` of a remote
        // term: the map has no text for it.
        let text = r#"{"@context": "https://remote.example/ctx", "@id": "https://ex.example/a", "by": {"chair": {"@id": "https://ex.example/b"}}}"#;
        let e = try_rename_iri(text, "https://far.example/role", "https://far.example/part")
            .unwrap_err();
        assert!(
            e.contains("@index") && e.contains("not in the workspace"),
            "{e}"
        );
        // A remote `@index` term the document uses as no map: the IRI is
        // written in full here, and renamed.
        let text = r#"{"@context": "https://remote.example/ctx", "@id": "https://ex.example/a", "by": "https://ex.example/b", "https://far.example/role": 1}"#;
        let edits = try_rename_iri(text, "https://far.example/role", "https://far.example/part");
        assert_eq!(edits.map(|e| e.len()), Ok(1));
        // The datatype of a term.
        let text = r#"{"@context": {"ex": "https://ex.example/", "d": {"@id": "ex:d", "@type": "ex:T"}},
  "@id": "ex:a", "d": "x", "ex:T": 1}"#;
        assert!(try_rename_iri(text, "https://ex.example/T", "https://ex.example/U").is_err());
        // A term that is also a prefix.
        let text =
            r#"{"@context": {"ex": "https://ex.example/"}, "@id": "ex:a", "ex": {"@id": "ex:b"}}"#;
        assert!(try_rename_iri(text, "https://ex.example/", "https://other.example/").is_err());
        // Nothing is refused where every use is written in the document.
        let text = r#"{"@context": {"ex": "https://ex.example/"}, "@id": "ex:a", "ex:p": 1}"#;
        assert_eq!(
            try_rename_iri(text, "https://ex.example/p", "https://ex.example/q")
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn a_rename_that_would_repeat_a_key_in_an_object_is_refused() {
        let text = r#"{"@context": {"ex": "https://ex.example/"}, "@id": "ex:a", "ex:p": 1, "ex:q": 2, "ex:r": {"ex:s": 3}}"#;
        let e = try_rename_iri(text, "https://ex.example/q", "https://ex.example/p").unwrap_err();
        assert!(e.contains("ex:p"), "{e}");
        // Another object may have the key.
        assert!(try_rename_iri(text, "https://ex.example/s", "https://ex.example/p").is_ok());
        // A term renamed to a key written in the same object (not a use).
        let text =
            r#"{"@context": {"ex": "https://ex.example/", "p": "ex:p"}, "p": 1, "@id": "ex:a"}"#;
        let key = text.rfind("\"p\"").unwrap() as u32 + 1;
        let rename = [(Span::new(key, key + 1), "@id")];
        let tree = Tree::new(text);
        let root = tree.root().unwrap();
        assert!(check_duplicate_keys(root, &rename).is_err());
        // The same edit where no key is repeated.
        let rename = [(Span::new(key, key + 1), "q")];
        assert!(check_duplicate_keys(root, &rename).is_ok());
    }

    #[test]
    fn keys_that_differ_only_by_their_escapes_are_the_same_key() {
        for text in [
            r#"{"@id":"urn:s","urn:old":1,"urn:new":2}"#,
            r#"{"@id":"urn:s","urn:old":1,"urn:\u006eew":2}"#,
            r#"{"@id":"urn:s","urn:old":1,"urn\u003anew":2}"#,
        ] {
            assert!(
                try_rename_iri(text, "urn:old", "urn:new").is_err(),
                "{text}"
            );
        }
        // An escaped key that stays different is no clash.
        let text = r#"{"@id":"urn:s","urn:old":1,"urn:\u006eext":2}"#;
        assert!(try_rename_iri(text, "urn:old", "urn:new").is_ok());
    }

    #[test]
    fn a_context_string_with_escapes_follows_the_term_it_names() {
        // The whole string is the term: it is written again, escapes and all.
        let text = r#"{"@context":{"p":"urn:prop","q":"\u0070"},"@id":"urn:s","p":1,"q":2}"#;
        let after = rename_term(text, "p", "r").unwrap();
        assert_eq!(
            after,
            r#"{"@context":{"r":"urn:prop","q":"r"},"@id":"urn:s","r":1,"q":2}"#
        );
        let text = r#"{"@context":{"p":"urn:prop","q":"p"},"@id":"urn:s","p":1,"q":2}"#;
        assert!(rename_term(text, "p", "r").is_ok());
        // The prefix of a compact IRI: its escapes are kept after it.
        let text =
            r#"{"@context":{"p":"https://example.org/","q":"\u0070:\u006b"},"@id":"urn:s","q":1}"#;
        let after = rename_term(text, "p", "r").unwrap();
        assert_eq!(
            after,
            r#"{"@context":{"r":"https://example.org/","q":"r:\u006b"},"@id":"urn:s","q":1}"#
        );
        // A context string that reads as a compact IRI with the new name
        // would change its IRI.
        let text =
            r#"{"@context":{"p":"https://example.org/","q":"\u0072:x"},"@id":"urn:s","q":1}"#;
        assert!(rename_term(text, "p", "r").is_err());
    }

    #[test]
    fn a_use_that_reads_as_the_new_name_is_a_clash() {
        let text = r#"{"@context":{"@vocab":"https://example.org/","p":"urn:prop"},"@id":"urn:s","p":1,"urn:x":{"\u0072":2}}"#;
        let e = rename_term(text, "p", "r").unwrap_err();
        assert!(e.contains("already used"), "{e}");
    }

    /// `_:b` is a blank node identifier, not a compact IRI with the prefix
    /// `_`: it does not take the name `_` from a term.
    #[test]
    fn a_blank_node_identifier_is_no_use_of_a_term_named_underscore() {
        let text = r#"{"@context":{"name":"urn:name","knows":{"@id":"urn:knows","@type":"@id"}},"@id":"_:b","name":"B","knows":"_:c"}"#;
        let after = rename_term(text, "name", "_").unwrap();
        assert_eq!(after, text.replace(r#""name":"#, r#""_":"#),);
        // In a context too.
        let text = r#"{"@context":{"name":"urn:name","node":"_:n"},"@id":"urn:s","name":"B"}"#;
        let after = rename_term(text, "name", "_").unwrap();
        assert_eq!(after, text.replace(r#""name":"#, r#""_":"#));
    }

    #[test]
    fn an_iri_rename_writes_only_a_spelling_that_reads_back_as_the_new_iri() {
        // `urn:new` is a compact IRI here: no spelling gives the new IRI.
        let text = r#"{"@context":{"urn":"https://example.org/"},"https://example.net/old":1}"#;
        let e = try_rename_iri(text, "https://example.net/old", "urn:new");
        assert!(e.is_err(), "{e:?}");
        // The same in a term's definition.
        let text =
            r#"{"@context":{"urn":"https://example.org/","t":"https://example.net/old"},"t":1}"#;
        let e = try_rename_iri(text, "https://example.net/old", "urn:new");
        assert!(e.is_err(), "{e:?}");
        // A new IRI that is a term of the context: a term brings its own
        // mapping, and the IRI written absolute would read as the term.
        let text = r#"{"@context":{"urn:new":{"@type":"@id"}},"@id":"urn:s","https://example.net/old":"x"}"#;
        let e = try_rename_iri(text, "https://example.net/old", "urn:new");
        assert!(e.is_err(), "{e:?}");
        // Where the new IRI reads back, the rename is made.
        let text = r#"{"@context":{"ex":"https://example.org/"},"@id":"urn:s","https://example.net/old":1}"#;
        let edits = try_rename_iri(text, "https://example.net/old", "urn:new").unwrap();
        assert_eq!(edits[0].text, "urn:new");
        // A use written with escapes is checked as it reads.
        let text = r#"{"@context":{"urn":"https://example.org/"},"https:\/\/example.net\/old":1}"#;
        let e = try_rename_iri(text, "https://example.net/old", "urn:new");
        assert!(e.is_err(), "{e:?}");
        // A context that is not the one the use was expanded in (an `@type`
        // value is read before the type's own context): the absolute IRI,
        // when it reads back there too.
        let text = r#"{"@context":{"ex":"https://ex.example/","T":{"@id":"ex:T","@context":{"ex":"https://other.example/","urn":"https://x.example/"}}},
  "@id":"urn:s","@type":["T","ex:U"],"ex:p":1}"#;
        let ix = parse_document(text, Some(BASE), &NoNetwork::default()).index;
        let ctx = ix.context_at(text.find("ex:U").unwrap() as u32).unwrap();
        let read = expand_iri(ctx, "ex:U", true, true);
        assert_eq!(read.as_deref(), Some("https://other.example/U"));
        let (after, _) = rename_iri(text, CTX, "https://ex.example/U", "https://ex.example/V");
        assert!(after.contains(r#"["T","https://ex.example/V"]"#), "{after}");
        assert!(try_rename_iri(text, "https://ex.example/U", "urn:V").is_err());
    }

    #[test]
    fn a_use_or_definition_with_escapes_keeps_its_form() {
        let text = r#"{"@context":{"ex":"https://ex.example/"},"@id":"ex:s","ex:a\/b":1}"#;
        let (after, _) = rename_iri(text, CTX, "https://ex.example/a/b", "https://ex.example/c");
        assert!(after.contains(r#""ex:c":1"#), "{after}");
        let text = r#"{"@context":{"t":"https:\/\/example.net\/old"},"@id":"urn:s","t":1}"#;
        let (after, _) = rename_iri(
            text,
            CTX,
            "https://example.net/old",
            "https://example.net/new",
        );
        assert!(
            after.contains(r#""t":"https://example.net/new""#),
            "{after}"
        );
    }

    // ---- the corpus ----

    /// Renames an IRI used in each form in a sample of the corpus (at most 120
    /// documents, spread over its sources; those that read without errors),
    /// and each term written in them;
    /// every graph must stay the same apart from the renamed IRI.
    #[test]
    fn corpus_renames_keep_the_graph() {
        let Some(index_path) = corpus_path("jsonld/index.tsv") else {
            return;
        };
        let dir = index_path.parent().unwrap().to_path_buf();
        let index = std::fs::read_to_string(index_path).unwrap();
        let mut loader = NoNetwork::default();
        let mut docs = Vec::new();
        for line in index.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            match cols[..] {
                ["doc", path, base, ..] => docs.push((path, base)),
                ["context", path, iri, ..] => {
                    let text = std::fs::read_to_string(dir.join(path)).unwrap();
                    loader = loader.with(iri, text.as_str());
                }
                _ => {}
            }
        }
        type IsForm = fn(&UseKind) -> bool;
        let forms: [(&str, IsForm); 5] = [
            ("compact", |k| matches!(k, UseKind::Compact { .. })),
            ("vocab", |k| matches!(k, UseKind::VocabRelative)),
            ("absolute", |k| matches!(k, UseKind::Absolute)),
            ("relative", |k| matches!(k, UseKind::Relative)),
            ("term", |k| matches!(k, UseKind::Term { .. })),
        ];
        let (mut read, mut iris, mut terms, mut refused) = (0, 0, 0, 0);
        let mut by_form = [0; 5];
        let mut failures = Vec::new();
        let step = docs.len().div_ceil(120).max(1);
        for (path, base) in docs.into_iter().step_by(step) {
            let text = std::fs::read_to_string(dir.join(path)).unwrap();
            let doc = parse_document(&text, Some(base), &loader);
            if doc
                .parsed
                .errors
                .iter()
                .any(|e| e.severity == Severity::Error)
            {
                continue;
            }
            read += 1;
            let ix = &doc.index;
            // The datatypes: a term's coercion is not a use, so not renamed.
            let datatypes: Vec<&str> = doc
                .parsed
                .triples
                .iter()
                .filter_map(|t| match &t.o {
                    Node::Literal { datatype, .. } => Some(datatype.as_str()),
                    _ => None,
                })
                .collect();
            // Every use of the IRI is one this rename edits.
            let renamable = |iri: &str| {
                oxiri::Iri::parse(iri).is_ok()
                    && !datatypes.contains(&iri)
                    && ix
                        .uses
                        .iter()
                        .filter(|u| u.iri.as_deref() == Some(iri))
                        .all(|u| {
                            let Some(id) = u.definition() else {
                                return true;
                            };
                            let d = ix.definition(id);
                            d.origin == Origin::Document
                                && !ix
                                    .uses_of(id)
                                    .any(|x| matches!(x.kind, UseKind::Compact { .. }))
                        })
            };
            for (i, (form, is)) in forms.iter().enumerate() {
                let Some(old) = ix
                    .uses
                    .iter()
                    .filter(|u| is(&u.kind))
                    .filter_map(|u| u.iri.as_deref())
                    .find(|iri| renamable(iri))
                else {
                    continue;
                };
                let cut = old.rfind(['/', '#', ':']).map_or(0, |i| i + 1);
                for new in [
                    format!("{}Renamed", old),
                    format!("{}renamed{}", &old[..cut], "Thing"),
                    "http://renamed.example/Thing".to_string(),
                ] {
                    let edits = iri_edits(&text, ix, old, &new, &mut |_| None)
                        .unwrap_or_else(|e| panic!("{path}: {old} -> {new}: {e}"));
                    assert!(edits.iter().all(|e| e.origin == Origin::Document));
                    let after = apply(&text, edits.into_iter().map(|e| (e.span, e.text)));
                    iris += 1;
                    by_form[i] += 1;
                    if let Err(e) =
                        same_graph(&text, &after, base, (&loader, &loader), Some((old, &new)))
                    {
                        failures.push(format!(
                            "{path}: {form} {old} -> {new}: {}",
                            e.lines().next().unwrap_or("")
                        ));
                    }
                }
            }
            // Each term (and alias) written in the document and used.
            for (n, d) in ix.definitions.iter().enumerate() {
                let id = DefId(n as u32);
                if d.origin != Origin::Document
                    || d.iri_span.is_none()
                    || ix.uses_of(id).next().is_none()
                {
                    continue;
                }
                let r = TermRename {
                    term: &d.term,
                    new: "zzRenamed",
                    prefix: term_definition(ix, d).is_some_and(|t| t.prefix),
                };
                match term_edits(&r, &text, ix, Some(id), &|_| false, Some(d.key)) {
                    Err(_) => refused += 1,
                    Ok(edits) => {
                        terms += 1;
                        let after = apply(&text, edits);
                        if let Err(e) = same_graph(&text, &after, base, (&loader, &loader), None) {
                            failures.push(format!(
                                "{path}: term {}: {}",
                                d.term,
                                e.lines().next().unwrap_or("")
                            ));
                        }
                    }
                }
            }
        }
        eprintln!(
            "{read} documents: {iris} IRI renames (compact {}, vocab {}, absolute {}, relative {}, term {}), {terms} term renames, {refused} refused",
            by_form[0], by_form[1], by_form[2], by_form[3], by_form[4]
        );
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
