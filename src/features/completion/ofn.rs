//! Completion in OWL Functional syntax, the one edit turtle-lsp makes in a
//! Functional document.
//!
//! What may come at the cursor is the grammar's ([`crate::ofn::expected`]),
//! read from the tokens before it, so it holds while the document is half
//! typed: inside `Ontology( … )` the keywords of its items, inside a
//! construct the keywords of the expressions its next operand may be, with
//! the entities of the kinds the slot names (classes in a class
//! expression's slot, object properties, data properties, datatypes,
//! individuals, annotation properties).
//!
//! - `prefix:` and part of a local name: the terms of that namespace, as in
//!   Turtle (the bundled vocabulary's and those the workspace uses), of the
//!   kinds the slot takes;
//! - anything else: the keywords, then the prefixes (declared, the
//!   project's, and well-known ones once something is typed), the terms
//!   of the declared namespaces of the right kinds, and, from two
//!   characters typed, vocabulary terms by local name. The keywords and
//!   prefixes keep their places under the cap of 200 when the terms alone
//!   would fill it.
//!
//! A term's kinds: an IRI of the reserved vocabulary has those section 2.4
//! of the structural specification allows; else those its types in the
//! workspace give (`Declaration( Class( :A ) )` types it `owl:Class`); else
//! its bundled vocabulary's (a class, any property, an individual); else
//! any property for one used as a predicate, and any kind for the rest.
//!
//! A term whose prefix the document does not declare (the project's, from
//! `prefixes.ttl` or the setting, or a well-known one) adds its
//! `Prefix( … )` declaration on accept, after the others
//! ([`crate::ofn::expected::Header`]). With snippets, a keyword is written
//! with its operands as placeholders. A full IRI (`<http://…`) gets
//! nothing. The ranking, the items and resolve are Turtle's.

use super::{
    Best, Candidate, Known, LIMIT, Slot, finish, fuzzy, items, local_name_candidates, local_of,
    namespace_terms_of, prefix_candidates, prefixed_terms, ranking, starts_with_lowercase,
};
use crate::analysis::{Analysis, Encoding};
use crate::knowledge::Knowledge;
use crate::ofn::expected::{self, Header, Iris};
use crate::ofn::signature::Entity;
use crate::ofn::tree::Keyword;
use crate::syntax::names::is_pn_local;
use crate::syntax::{Iri, PrefixMap};
use crate::vocab::TermKind;
use lsp_types::*;
use rustc_hash::FxHashSet;

/// The directive item details name.
const DIRECTIVE: &str = "Prefix";

pub(super) fn complete(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    offset: usize,
    snippets: bool,
    project: &PrefixMap,
) -> CompletionResponse {
    let text: &str = &a.text;
    let Some(e) = expected::at(text, &a.parsed, offset as u32) else {
        return CompletionResponse::Array(vec![]);
    };
    let typed = &text[e.word.start as usize..offset];
    let replace = a.range(enc, e.word);
    let prefixes = expected::prefixes(&a.parsed);
    // The project's prefixes are written as the declared ones are, and add
    // their declaration on accept; a declared name wins.
    let known = if project.is_empty() {
        std::borrow::Cow::Borrowed(&prefixes)
    } else {
        let mut known = project.clone();
        known.extend(prefixes.iter().map(|(p, ns)| (p.clone(), ns.clone())));
        std::borrow::Cow::Owned(known)
    };
    // The terms, and the keywords and prefixes, which keep their places
    // under the cap: a slot of a large ontology has more than it of terms.
    let mut extras = Vec::new();
    let incomplete = !typed.contains(':');
    if incomplete {
        for &kw in &e.keywords {
            if fuzzy(typed, kw.as_str()) {
                extras.push(Candidate::plain(
                    kw.as_str().to_string(),
                    CompletionItemKind::KEYWORD,
                    written(kw, &|_, name| name.to_string()),
                    1,
                ));
            }
        }
    }
    let Some(cands) = terms_with(k, typed, &e.iris, &prefixes, &known, &mut extras) else {
        return CompletionResponse::Array(vec![]);
    };
    let at = super::typed_term(a, k, offset as u32);
    let (mut cands, cut) = listed(cands, extras, typed, &e.iris, k, &prefixes, at);
    // A name a `(` follows is a constructor's: only another one fits.
    let paren = e.paren;
    if paren {
        cands.retain(|c| c.kind == CompletionItemKind::KEYWORD);
    }
    let incomplete = incomplete || cut;
    let header = std::cell::OnceCell::new();
    let mut items = items(cands, replace, &prefixes, DIRECTIVE, |p, ns| {
        let header = header.get_or_init(|| Header::of(text, &a.parsed));
        // A name declared with an IRI in error: a second declaration
        // would be another error.
        if header.names.iter().any(|n| n == p) {
            return None;
        }
        let (at, new_text) = header.declare(text, p, ns);
        let pos = a.position(enc, at);
        Some(TextEdit::new(Range::new(pos, pos), new_text))
    });
    if text[..e.word.start as usize].trim_end().ends_with("^^") {
        super::no_lang_string(&mut items);
    }
    if snippets && !paren {
        for item in &mut items {
            snippet(item);
        }
    }
    super::spaced(&mut items, replace, text, e.word.end as usize);
    debug_assert!(items.len() <= LIMIT);
    CompletionResponse::List(CompletionList {
        is_incomplete: incomplete,
        items,
    })
}

/// The terms `iris` takes that match `typed` (a prefixed name, or part of
/// a local name), written with `prefixes`: after `prefix:` that
/// namespace's; else the declared namespaces', and vocabulary terms by
/// local name, and the prefixes that match, added to `extras`. `None` after
/// `prefix:` where nothing is offered.
pub(super) fn terms(
    k: &Knowledge,
    typed: &str,
    iris: &Iris,
    prefixes: &PrefixMap,
    extras: &mut Vec<Candidate>,
) -> Option<Vec<Candidate>> {
    terms_with(k, typed, iris, prefixes, prefixes, extras)
}

/// [`terms`], where `known` is `declared` and the prefixes that may be
/// written undeclared (the project's): a prefix, and a term written with
/// one, adds its declaration on accept, as a well-known one does.
fn terms_with(
    k: &Knowledge,
    typed: &str,
    iris: &Iris,
    declared: &PrefixMap,
    known: &PrefixMap,
    extras: &mut Vec<Candidate>,
) -> Option<Vec<Candidate>> {
    let slot = slot_of(iris);
    let fits = |iri: &str, known: Known| fits(k, iris, iri, known.vocab());
    let promoted = |_: Iri| false;
    let best = Best {
        typed,
        promoted: &promoted,
    };
    if let Some((pfx, local)) = typed.split_once(':') {
        if *iris == Iris::None {
            return None;
        }
        let mut cands = prefixed_terms(k, pfx, local, slot, known, Some(best), &fits)?;
        declare(&mut cands, declared, known);
        return Some(cands);
    }
    let mut cands = Vec::new();
    if *iris != Iris::None {
        // The well-known prefixes once something is typed, as in Turtle.
        let from = extras.len();
        prefix_candidates(extras, typed, known, DIRECTIVE, false);
        declare(&mut extras[from..], declared, known);
        // The terms of the declared namespaces, read in one pass.
        let mut seen = FxHashSet::default();
        let named: Vec<(&str, &str)> = declared
            .iter()
            .map(|(p, ns)| (p.as_str(), ns.as_str()))
            .filter(|(_, ns)| seen.insert(*ns))
            .collect();
        let nss: Vec<&str> = named.iter().map(|(_, ns)| *ns).collect();
        for ((p, ns), terms) in named.iter().zip(k.terms_by_namespace(&nss)) {
            let label = |l: &str| format!("{p}:{l}");
            cands.extend(namespace_terms_of(
                k,
                ns,
                terms,
                typed,
                slot,
                &label,
                None,
                Some(best),
                &fits,
                &is_pn_local,
            ));
        }
        local_name_candidates(&mut cands, typed, slot, known, &fits);
        declare(&mut cands, declared, known);
        // A term of a namespace in scope is found twice: keep the first.
        let mut labels = FxHashSet::default();
        cands.retain(|c| labels.insert(c.label.clone()));
    }
    Some(cands)
}

/// Each of `cands` written with a prefix that `known` binds and
/// `declared` does not adds that declaration on accept.
fn declare(cands: &mut [Candidate], declared: &PrefixMap, known: &PrefixMap) {
    if known.len() == declared.len() {
        return;
    }
    for c in cands {
        if let Some((p, _)) = c.label.split_once(':')
            && !declared.contains_key(p)
            && let Some(ns) = known.get(p)
        {
            c.import = Some((p.to_string(), ns.clone()));
        }
    }
}

/// The terms `cands` and the other candidates `extras` (keywords,
/// prefixes) ranked where `iris` are expected, without the term `at`
/// being typed ([`super::typed_term`]), the terms cut so that the
/// others keep their places under the cap, merged in that order; and
/// whether some were left out.
pub(super) fn listed(
    mut cands: Vec<Candidate>,
    mut extras: Vec<Candidate>,
    typed: &str,
    iris: &Iris,
    k: &Knowledge,
    prefixes: &PrefixMap,
    at: Option<Iri>,
) -> (Vec<Candidate>, bool) {
    let slot = slot_of(iris);
    let ranked = ranking::Ranking::default;
    let mut incomplete = finish(&mut cands, ranked(), slot, typed, k, prefixes, at);
    incomplete |= finish(&mut extras, ranked(), slot, typed, k, prefixes, at);
    let room = LIMIT.saturating_sub(extras.len());
    if cands.len() > room {
        cands.truncate(room);
        incomplete = true;
    }
    (merged(cands, extras, typed), incomplete)
}

/// Two lists in [`finish`]'s order, merged in that order.
fn merged(a: Vec<Candidate>, b: Vec<Candidate>, typed: &str) -> Vec<Candidate> {
    let lower = typed.rsplit(':').next().unwrap_or("").to_lowercase();
    let key = |c: &Candidate| {
        let typed_first = !starts_with_lowercase(local_of(&c.label), &lower);
        (c.tier, c.rank, typed_first, c.label.len(), c.label.clone())
    };
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut a, mut b) = (a.into_iter().peekable(), b.into_iter().peekable());
    loop {
        let next = match (a.peek(), b.peek()) {
            (Some(x), Some(y)) if key(y) < key(x) => b.next(),
            (Some(_), _) => a.next(),
            (None, _) => b.next(),
        };
        match next {
            Some(c) => out.push(c),
            None => return out,
        }
    }
}

/// `kw` written with its operands, each written by `operand(number, name)`.
pub(super) fn written(kw: Keyword, operand: &dyn Fn(usize, &str) -> String) -> String {
    let ops: Vec<String> = match kw {
        Keyword::Prefix => {
            return format!(
                "Prefix({}:=<{}>)",
                operand(1, "ex"),
                operand(2, "http://example.org/")
            );
        }
        Keyword::Ontology => vec![operand(1, "<http://example.org/ontology>")],
        _ => expected::operands(kw)
            .iter()
            .enumerate()
            .map(|(i, name)| operand(i + 1, name))
            .collect(),
    };
    format!("{}({})", kw.as_str(), ops.join(" "))
}

/// A keyword's item, written as a snippet with its operands.
fn snippet(item: &mut CompletionItem) {
    if item.kind != Some(CompletionItemKind::KEYWORD) {
        return;
    }
    let Some(kw) = Keyword::of(&item.label) else {
        return;
    };
    if let Some(CompletionTextEdit::Edit(edit)) = &mut item.text_edit {
        edit.new_text = written(kw, &|i, name| format!("${{{i}:{name}}}"));
        item.insert_text_format = Some(InsertTextFormat::SNIPPET);
    }
}

/// The Turtle slot whose ranking fits what is expected.
pub(super) fn slot_of(iris: &Iris) -> Slot {
    match iris {
        Iris::Of(kinds) => match kinds.first() {
            Some(Entity::Class) => Slot::Class,
            Some(Entity::Datatype) => Slot::Datatype,
            Some(Entity::ObjectProperty | Entity::DataProperty | Entity::AnnotationProperty) => {
                Slot::Predicate
            }
            Some(Entity::NamedIndividual) | None => Slot::Object,
        },
        Iris::None | Iris::Any => Slot::Object,
    }
}

/// Whether the term `iri` (of kind `vocab` in the bundled vocabulary) may
/// be offered where `iris` are expected: whether one of its kinds is.
pub(super) fn fits(k: &Knowledge, iris: &Iris, iri: &str, vocab: Option<TermKind>) -> bool {
    match iris {
        Iris::None => false,
        Iris::Any => true,
        Iris::Of(want) => {
            let have = kinds(k, iri, vocab);
            want.iter().any(|e| have.contains(e))
        }
    }
}

/// The kinds of entity `iri` may name: see the module doc; a term with no
/// type is a class or a property by its super-class or super-property
/// statements, as [`Knowledge::term_kind`] says. A type that
/// gives several kinds (`owl:FunctionalProperty`: an object or a data
/// property) adds them only when no type that gives one kind names one of
/// them (`owl:DatatypeProperty`).
fn kinds(k: &Knowledge, iri: &str, vocab: Option<TermKind>) -> Vec<Entity> {
    if let Some(r) = Entity::reserved(iri, vocab == Some(TermKind::Class)) {
        return r.to_vec();
    }
    let types = k.types(iri);
    if !types.is_empty() {
        let of = |t: &Iri| Entity::typed_by(t).unwrap_or(&[Entity::NamedIndividual]);
        let mut out: Vec<Entity> = Vec::new();
        for one in types.iter().map(of).filter(|of| of.len() == 1) {
            if !out.contains(&one[0]) {
                out.push(one[0]);
            }
        }
        let decided = out.len();
        for of in types.iter().map(of).filter(|of| of.len() > 1) {
            if !of.iter().any(|e| out[..decided].contains(e)) {
                for e in of {
                    if !out.contains(e) {
                        out.push(*e);
                    }
                }
            }
        }
        return out;
    }
    let properties = vec![
        Entity::ObjectProperty,
        Entity::DataProperty,
        Entity::AnnotationProperty,
    ];
    // The subject of `rdfs:subClassOf` or `rdfs:subPropertyOf`, untyped.
    use crate::knowledge::{TERM_CLASS, TERM_PROPERTY};
    match k.term_kind(iri) & (TERM_CLASS | TERM_PROPERTY) {
        0 => {}
        TERM_CLASS => return vec![Entity::Class],
        TERM_PROPERTY => return properties,
        _ => return [&[Entity::Class][..], &properties].concat(),
    }
    match vocab {
        Some(TermKind::Class) => vec![Entity::Class],
        Some(TermKind::Property) => properties,
        Some(TermKind::Individual) => vec![Entity::NamedIndividual],
        None if k.used_as_predicate(iri) => properties,
        None => Entity::ALL.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use crate::analysis::{Analysis, Encoding};
    use crate::knowledge::{Knowledge, Source};
    use lsp_types::*;
    use std::sync::Arc;

    const URI: &str = "file:///w/onto.ofn";

    /// A document whose `|` is the cursor, and the workspace around it:
    /// the document and `others` (URI, text).
    struct At {
        a: Arc<Analysis>,
        k: Knowledge,
        pos: Position,
    }

    fn at_doc(text: &str) -> At {
        at(text, &[])
    }

    fn at(text: &str, others: &[(&str, &str)]) -> At {
        let cursor = text.find('|').expect("a cursor");
        let text = text.replacen('|', "", 1);
        let a = Arc::new(Analysis::new(URI.into(), &text, Arc::default(), true));
        let mut k = Knowledge::default();
        k.set(URI, Source::Open, a.clone());
        for (uri, t) in others {
            let o = Arc::new(Analysis::new(uri.to_string(), t, Arc::default(), true));
            k.set(uri, Source::Disk, o);
        }
        let pos = a.position(Encoding::Utf16, cursor as u32);
        At { a, k, pos }
    }

    impl At {
        fn list(&self, snippets: bool) -> CompletionList {
            match super::super::complete_in(&self.a, &self.k, Encoding::Utf16, self.pos, snippets) {
                CompletionResponse::List(l) => l,
                CompletionResponse::Array(items) => CompletionList {
                    is_incomplete: false,
                    items,
                },
            }
        }

        fn items(&self) -> Vec<CompletionItem> {
            self.list(false).items
        }

        fn labels(&self) -> Vec<String> {
            self.items().into_iter().map(|i| i.label).collect()
        }

        fn item(&self, label: &str) -> CompletionItem {
            let items = self.items();
            let labels: Vec<_> = items.iter().map(|i| i.label.clone()).collect();
            items
                .into_iter()
                .find(|i| i.label == label)
                .unwrap_or_else(|| panic!("{label} not in {labels:?}"))
        }

        /// The range the item's text replaces.
        fn replaced(&self, label: &str) -> Range {
            match self.item(label).text_edit {
                Some(CompletionTextEdit::Edit(e)) => e.range,
                other => panic!("{other:?}"),
            }
        }

        fn range(&self, from: u32, to: u32) -> Range {
            Range::new(
                self.a.position(Encoding::Utf16, from),
                self.a.position(Encoding::Utf16, to),
            )
        }
    }

    /// A small ontology: a class, an object property, a data property, an
    /// annotation property and an individual, all of `http://example.org/o#`.
    fn onto(axioms: &str) -> String {
        format!(
            "Prefix(:=<http://example.org/o#>)\n\
             Prefix(skos:=<http://www.w3.org/2004/02/skos/core#>)\n\
             Ontology(<http://example.org/o>\n\
             Declaration(Class(:Pump))\n\
             Declaration(ObjectProperty(:feeds))\n\
             Declaration(DataProperty(:power))\n\
             Declaration(AnnotationProperty(:note))\n\
             Declaration(NamedIndividual(:p1))\n\
             {axioms}\n)\n"
        )
    }

    /// A literal's datatype is never `rdf:langString`: a literal with
    /// `^^` has no language tag, and with none it is an error.
    #[test]
    fn a_literal_s_datatype_is_not_rdf_lang_string() {
        for (axiom, other) in [
            ("DataPropertyAssertion(:power :p1 \"1\"^^rdf:lang|)", None),
            (
                "DataPropertyAssertion(:power :p1 \"1\"^^rdf:|)",
                Some("rdf:PlainLiteral"),
            ),
        ] {
            let labels = at_doc(&onto(axiom)).labels();
            let found = other.is_none_or(|o| labels.iter().any(|l| l == o));
            assert!(found, "{axiom}: {labels:?}");
            assert!(
                !labels.iter().any(|l| l == "rdf:langString"),
                "{axiom}: {labels:?}"
            );
        }
    }

    /// Oracle finding O1: on a constructor's name, which a `(` follows,
    /// only another constructor fits: a term there leaves the operands
    /// behind (`:Hose(:feeds :Pump)`).
    #[test]
    fn a_name_before_a_paren_is_replaced_by_keywords_only() {
        for axiom in [
            "SubClassOf(:Pump |ObjectSomeValuesFrom(:feeds :Pump))",
            "SubClassOf(:Pump Ob|jectSomeValuesFrom(:feeds :Pump))",
        ] {
            let items = at_doc(&onto(axiom)).items();
            assert!(
                items.iter().any(|i| i.label == "ObjectAllValuesFrom"),
                "{axiom}"
            );
            let terms: Vec<_> = items
                .iter()
                .filter(|i| i.kind != Some(CompletionItemKind::KEYWORD))
                .map(|i| &i.label)
                .collect();
            assert!(terms.is_empty(), "{axiom}: {terms:?}");
        }
    }

    /// Neon review: a `(` after `HasKey`'s class slot opens the key list,
    /// not the operands of a name typed there: the classes are offered.
    #[test]
    fn a_key_list_after_the_cursor_is_no_operand_list() {
        for axiom in ["HasKey(| (:feeds) ())", "HasKey(|(:feeds) ())"] {
            let labels = at_doc(&onto(axiom)).labels();
            for want in [":Pump", "ObjectUnionOf"] {
                assert!(labels.iter().any(|l| l == want), "{axiom}: {labels:?}");
            }
        }
        // A name written before it is a constructor's.
        let items = at_doc(&onto("HasKey(O|bjectUnionOf(:Pump) (:feeds) ())")).items();
        assert!(
            items
                .iter()
                .all(|i| i.kind == Some(CompletionItemKind::KEYWORD))
        );
        assert!(!items.is_empty());
    }

    /// Oracle finding: with nothing typed before a string that fills the
    /// construct's last slot, no term or keyword fits: nothing is offered
    /// (a term was one operand too many, `:Pump rdf:nil "pump"`).
    #[test]
    fn nothing_is_offered_before_a_string() {
        for axiom in [
            "AnnotationAssertion(:note :Pump |\"pump\")",
            "AnnotationAssertion(:note :Pump |\"pump\"@en)",
            // Neon review: white space or a comment before the string.
            "AnnotationAssertion(:note :Pump | \"pump\")",
            "AnnotationAssertion(:note :Pump | # c\n\"pump\")",
            "DataPropertyAssertion(:power :p1 | \"1\")",
            "DataOneOf(| \"a\")",
        ] {
            assert_eq!(
                at_doc(&onto(axiom)).labels(),
                Vec::<String>::new(),
                "{axiom}"
            );
        }
        // Typed text before it is still completed.
        let labels = at_doc(&onto("AnnotationAssertion(:note :Pu|\"pump\")")).labels();
        assert!(labels.iter().any(|l| l == ":Pump"), "{labels:?}");
    }

    /// Neon review: where a construct's next slot is followed by one a
    /// string fills (a value after its property), the slot is offered, and
    /// an item accepted is not joined to the string.
    #[test]
    fn a_slot_before_a_string_s_slot_is_offered() {
        let ontology =
            |a: &str| format!("Prefix(:=<http://example.org/o#>)\nOntology(<urn:o> {a})\n");
        for (text, label, written) in [
            (
                ontology("Annotation(|\"pump\")"),
                "rdfs:label",
                "rdfs:label ",
            ),
            (
                onto("SubClassOf(:Pump DataHasValue(|\"1\"^^xsd:integer))"),
                ":power",
                ":power ",
            ),
            (
                onto("SubClassOf(:Pump DataHasValue(| \"1\"))"),
                ":power",
                ":power",
            ),
            (
                onto(
                    "SubClassOf(:Pump DataHasValue(:power DatatypeRestriction(xsd:integer |\"1\")))",
                ),
                "xsd:minInclusive",
                "xsd:minInclusive ",
            ),
            // Neon re-check: slots still to fill before the string's.
            (onto("DataPropertyAssertion(| \"1\")"), ":power", ":power"),
            (
                onto("NegativeDataPropertyAssertion(| \"1\")"),
                ":power",
                ":power",
            ),
            (onto("AnnotationAssertion(| \"pump\")"), ":note", ":note"),
            (
                onto("DLSafeRule(Body(DataPropertyAtom(| \"1\")) Head())"),
                ":power",
                ":power",
            ),
            (
                onto("SubClassOf(:Pump DataSomeValuesFrom(:power DatatypeRestriction(| \"1\")))"),
                "xsd:integer",
                "xsd:integer",
            ),
            (
                ontology("Annotation(| \"pump\")"),
                "Annotation",
                "Annotation",
            ),
        ] {
            let at = at_doc(&text);
            let item = at.item(label);
            let Some(CompletionTextEdit::Edit(e)) = item.text_edit else {
                panic!("{text}: no edit")
            };
            assert_eq!(e.new_text, written, "{text}");
        }
    }

    #[test]
    fn a_prefixed_name_offers_the_terms_of_its_namespace() {
        let text = onto("SubClassOf(:Pump skos:Con|)");
        let at = at(&text, &[]);
        let concept = at.item("skos:Concept");
        // The vocabulary's label, as Turtle shows it.
        assert_eq!(concept.detail.as_deref(), Some("Concept"));
        assert_eq!(concept.kind, Some(CompletionItemKind::CLASS));
        let start = text.find("skos:Con").unwrap() as u32;
        assert_eq!(at.replaced("skos:Concept"), at.range(start, start + 8));
        // Declared already: nothing to add.
        assert!(concept.additional_text_edits.is_none());
    }

    #[test]
    fn a_bare_slot_offers_the_terms_of_its_kind_the_expressions_and_the_prefixes() {
        let text = onto("SubClassOf(:Pump |)");
        let labels = at(&text, &[]).labels();
        let has = |l: &str| labels.iter().any(|x| x == l);
        for want in [
            ":Pump",
            "owl:Thing",
            "ObjectSomeValuesFrom",
            "ObjectIntersectionOf",
            "skos:",
            ":",
        ] {
            assert!(has(want), "{want} not in {labels:?}");
        }
        // Not a class; not a class expression; annotations come first.
        for not in [
            ":feeds",
            ":power",
            ":note",
            ":p1",
            "owl:sameAs",
            "rdfs:label",
            "SubClassOf",
            "Annotation",
            "ObjectInverseOf",
        ] {
            assert!(!has(not), "{not} in {labels:?}");
        }
        // The class first.
        assert_eq!(labels[0], ":Pump", "{labels:?}");
    }

    #[test]
    fn each_slot_takes_the_entities_its_signature_names() {
        let cases: [(&str, &[&str], &[&str]); 7] = [
            (
                "ObjectPropertyAssertion(|",
                &[
                    ":feeds",
                    "owl:topObjectProperty",
                    "ObjectInverseOf",
                    "Annotation",
                ],
                &[":Pump", ":power", ":p1", ":note"],
            ),
            (
                "ObjectPropertyAssertion(:feeds |",
                &[":p1"],
                &[":feeds", ":Pump", "Annotation", "ObjectInverseOf"],
            ),
            (
                "DataPropertyAssertion(|",
                &[":power", "owl:topDataProperty"],
                &[":feeds", ":Pump", ":p1"],
            ),
            ("ClassAssertion(:Pump |", &[":p1"], &[":Pump", ":feeds"]),
            (
                "AnnotationAssertion(|",
                &[":note", "rdfs:label", "skos:prefLabel", "Annotation"],
                &[":Pump", ":feeds", ":power", ":p1", "owl:Thing"],
            ),
            (
                "DataPropertyRange(:power |",
                &[
                    "xsd:integer",
                    "rdfs:Literal",
                    "DataOneOf",
                    "DatatypeRestriction",
                ],
                &[":Pump", "xsd:minInclusive", "ObjectSomeValuesFrom"],
            ),
            (
                "Declaration(|",
                &["Class", "ObjectProperty", "NamedIndividual", "Annotation"],
                &[":Pump", "SubClassOf", "ObjectSomeValuesFrom"],
            ),
        ];
        for (axiom, want, not) in cases {
            let labels = at(&onto(axiom), &[]).labels();
            for w in want {
                assert!(
                    labels.iter().any(|l| l == w),
                    "{axiom}: {w} not in {labels:?}"
                );
            }
            for n in not {
                assert!(!labels.iter().any(|l| l == n), "{axiom}: {n} in {labels:?}");
            }
        }
        // A prefixed name is filtered the same way: a literal's datatype.
        let labels = at(
            &onto("DataPropertyAssertion(:power :p1 \"1\"^^xsd:int|)"),
            &[],
        )
        .labels();
        assert!(labels.iter().any(|l| l == "xsd:integer"), "{labels:?}");
        let labels = at(&onto("SubClassOf(:Pump :|)"), &[]).labels();
        assert_eq!(labels, [":Pump"]);
    }

    /// A term with no type that a `SubClassOf` axiom names as the sub
    /// class is a class, as the other features say (`Knowledge::term_kind`).
    #[test]
    fn a_sub_class_with_no_type_is_a_class() {
        let text = "Prefix(:=<http://example.org/o#>)\n\
                    Ontology(<http://example.org/o>\n\
                    SubClassOf(:Puppy :Dog)\n\
                    Declaration(ObjectProperty(:feeds))\n\
                    ObjectPropertyAssertion(|\n)\n";
        let labels = at(text, &[]).labels();
        assert!(labels.iter().any(|l| l == ":feeds"), "{labels:?}");
        assert!(!labels.iter().any(|l| l == ":Puppy"), "{labels:?}");
        let text = text.replace("ObjectPropertyAssertion(|", "SubClassOf(:Dog |");
        let labels = at(&text, &[]).labels();
        assert!(labels.iter().any(|l| l == ":Puppy"), "{labels:?}");
    }

    /// A term with no type that is a sub class and a sub property is a
    /// class and a property, and no individual.
    #[test]
    fn a_sub_class_and_sub_property_with_no_type_is_both() {
        let text = "Prefix(:=<http://example.org/o#>)\n\
                    Ontology(<http://example.org/o>\n\
                    SubClassOf(:Both :Dog)\n\
                    SubObjectPropertyOf(:Both :feeds)\n\
                    Declaration(ObjectProperty(:feeds))\n\
                    Declaration(NamedIndividual(:rex))\n\
                    ClassAssertion(:Dog |)\n)\n";
        let labels = at(text, &[]).labels();
        assert!(labels.iter().any(|l| l == ":rex"), "{labels:?}");
        assert!(!labels.iter().any(|l| l == ":Both"), "{labels:?}");
        for slot in ["SubClassOf(:Dog |", "ObjectPropertyAssertion(|"] {
            let text = text.replace("ClassAssertion(:Dog |", slot);
            let labels = at(&text, &[]).labels();
            assert!(labels.iter().any(|l| l == ":Both"), "{slot}: {labels:?}");
        }
    }

    /// A3-4: `owl:FunctionalProperty` types data and object properties
    /// alike, so beside `owl:DatatypeProperty` it adds no object property.
    #[test]
    fn a_functional_data_property_is_no_object_property() {
        let labels = |axiom: &str| {
            at(
                &onto(&format!("FunctionalDataProperty(:power)\n{axiom}")),
                &[],
            )
            .labels()
        };
        let data = labels("DataPropertyAssertion(|");
        assert!(data.iter().any(|l| l == ":power"), "{data:?}");
        let object = labels("ObjectPropertyAssertion(|");
        assert!(object.iter().any(|l| l == ":feeds"), "{object:?}");
        assert!(!object.iter().any(|l| l == ":power"), "{object:?}");
        // Typed only `owl:FunctionalProperty`, it may be either.
        let text = "Prefix(:=<http://example.org/o#>)\n\
                    Ontology(<http://example.org/o>\n\
                    FunctionalObjectProperty(:f)\n\
                    ObjectPropertyAssertion(|\n)\n";
        let labels = at(text, &[]).labels();
        assert!(labels.iter().any(|l| l == ":f"), "{labels:?}");
    }

    #[test]
    fn the_keywords_follow_the_grammar() {
        // Before the ontology, its header; inside it, its items: after the
        // axioms, axioms only.
        let labels = at("Prefix(:=<http://example.org/o#>)\n|", &[]).labels();
        assert_eq!(labels, ["Prefix", "Ontology"]);
        let text = onto("|");
        let labels = at(&text, &[]).labels();
        for want in [
            "Declaration",
            "SubClassOf",
            "EquivalentClasses",
            "DLSafeRule",
        ] {
            assert!(labels.iter().any(|l| l == want), "{want} not in {labels:?}");
        }
        for not in [
            "ObjectSomeValuesFrom",
            "Class",
            "Prefix",
            ":Pump",
            "skos:",
            "Import",
            "Annotation",
        ] {
            assert!(!labels.iter().any(|l| l == not), "{not} in {labels:?}");
        }
        // After a declaration among the items (an error), still the items.
        let labels = at(&onto("Prefix(more:=<http://example.org/more/>)\n|"), &[]).labels();
        assert!(labels.iter().any(|l| l == "SubClassOf"), "{labels:?}");
        assert!(!labels.iter().any(|l| l == "Ontology"), "{labels:?}");
        // What is typed filters them, and is what the item replaces.
        let text = onto("SubCl|");
        let at = at(&text, &[]);
        assert_eq!(at.labels()[0], "SubClassOf");
        let start = text.find("SubCl").unwrap() as u32;
        assert_eq!(at.replaced("SubClassOf"), at.range(start, start + 5));
    }

    #[test]
    fn with_snippets_a_keyword_is_written_with_its_operands() {
        let at = at(&onto("SubClassOf(:Pump Obj|"), &[]);
        let item = |snippets: bool| {
            let items = at.list(snippets).items;
            items
                .into_iter()
                .find(|i| i.label == "ObjectSomeValuesFrom")
                .unwrap()
        };
        let text = |i: &CompletionItem| match &i.text_edit {
            Some(CompletionTextEdit::Edit(e)) => e.new_text.clone(),
            other => panic!("{other:?}"),
        };
        let plain = item(false);
        assert_eq!(text(&plain), "ObjectSomeValuesFrom");
        assert_eq!(plain.insert_text_format, None);
        assert_eq!(
            plain.detail.as_deref(),
            Some("ObjectSomeValuesFrom(objectProperty class)")
        );
        let snippet = item(true);
        assert_eq!(
            text(&snippet),
            "ObjectSomeValuesFrom(${1:objectProperty} ${2:class})"
        );
        assert_eq!(snippet.insert_text_format, Some(InsertTextFormat::SNIPPET));
        // An axiom: its annotations are left out.
        let at = at_doc(&onto("SubCl|"));
        let items = at.list(true).items;
        let sub = items.iter().find(|i| i.label == "SubClassOf").unwrap();
        assert_eq!(text(sub), "SubClassOf(${1:class} ${2:class})");
        // A `(` after the word, or after a space: the keyword alone.
        for written in ["SubCl|(:Pump owl:Thing)", "SubCl| (:Pump owl:Thing)"] {
            let at = at_doc(&onto(written));
            let items = at.list(true).items;
            let sub = items.iter().find(|i| i.label == "SubClassOf").unwrap();
            assert_eq!(text(sub), "SubClassOf", "{written}");
        }
    }

    /// Story 18: a `(` after a comment is the keyword's too.
    #[test]
    fn a_snippet_sees_the_paren_after_a_comment() {
        let at = at_doc(&onto("SubCl| # the pump\n(:Pump owl:Thing)"));
        let items = at.list(true).items;
        let sub = items.iter().find(|i| i.label == "SubClassOf").unwrap();
        let Some(CompletionTextEdit::Edit(e)) = &sub.text_edit else {
            panic!("no edit")
        };
        assert_eq!(e.new_text, "SubClassOf");
        assert_eq!(sub.insert_text_format, None);
    }

    /// Story 15: each item offered among the ontology's items, written with
    /// operands, is read where it stands: no item out of its phase.
    #[test]
    fn an_offered_item_is_read_in_its_phase() {
        let operand = |_: usize, name: &str| {
            match name {
                "literal" | "value" => "\"x\"",
                "n" => "1",
                "entity" => "Class(<urn:C>)",
                "(objectProperties)" | "(dataProperties)" => "()",
                "Body()" => "Body()",
                "Head()" => "Head()",
                _ => "<urn:x>",
            }
            .to_string()
        };
        let label = "<http://www.w3.org/2000/01/rdf-schema#label>";
        for items in [
            String::new(),
            "Import(<urn:i>)\n".into(),
            format!("Annotation({label} \"x\")\n"),
            "Declaration(Class(<urn:X>))\n".into(),
        ] {
            let marked = format!("Ontology(<urn:o>\n{items}|\n)\n");
            let offered = at_doc(&marked).labels();
            for kw in offered
                .iter()
                .filter_map(|l| crate::ofn::tree::Keyword::of(l))
            {
                let text = marked.replace('|', &super::written(kw, &operand));
                let parsed = crate::ofn::parse(&text, None);
                let out_of_phase: Vec<_> = parsed
                    .errors
                    .iter()
                    .filter(|e| e.message().contains("comes before"))
                    .map(|e| e.message())
                    .collect();
                assert_eq!(out_of_phase, Vec::<&str>::new(), "{text}");
            }
        }
    }

    /// The declaration an item adds, as (line, character, text).
    fn added(item: &CompletionItem) -> (u32, u32, String) {
        let edits = item.additional_text_edits.as_ref().expect("a declaration");
        assert_eq!(edits.len(), 1, "{edits:?}");
        let e = &edits[0];
        assert_eq!(e.range.start, e.range.end);
        (
            e.range.start.line,
            e.range.start.character,
            e.new_text.clone(),
        )
    }

    #[test]
    fn a_term_of_an_undeclared_prefix_adds_its_declaration_after_the_others() {
        let text = onto("SubClassOf(:Pump foaf:Ag|)");
        let at = at_doc(&text);
        let agent = at.item("foaf:Agent");
        let foaf = "Prefix(foaf:=<http://xmlns.com/foaf/0.1/>)\n";
        // At the start of the line after the last declaration.
        assert_eq!(added(&agent), (2, 0, foaf.into()));
        assert_eq!(
            agent.label_details.and_then(|d| d.description).as_deref(),
            Some("+Prefix")
        );
        // The prefix itself, while it is typed.
        let at = at_doc(&onto("SubClassOf(:Pump foa|)"));
        assert_eq!(added(&at.item("foaf:")).2, foaf);
        // No declaration: before `Ontology(`, after the comments.
        let text = "# An ontology.\nOntology(<http://example.org/o>\nSubClassOf(<http://example.org/A> foaf:Ag|)\n)\n";
        assert_eq!(added(&at_doc(text).item("foaf:Agent")), (1, 0, foaf.into()));
        // A comment after the last declaration stays on its line.
        let text = "Prefix(:=<http://example.org/o#>) # mine\r\nOntology(\r\nSubClassOf(:A foaf:Ag|)\r\n)\r\n";
        let crlf = foaf.replace('\n', "\r\n");
        assert_eq!(added(&at_doc(text).item("foaf:Agent")), (1, 0, crlf));
        // A declaration with something after it on its line: a line of its own.
        let text = "Prefix(:=<http://example.org/o#>) Ontology(\nSubClassOf(:A foaf:Ag|)\n)\n";
        let line = "\nPrefix(foaf:=<http://xmlns.com/foaf/0.1/>)".to_string();
        assert_eq!(added(&at_doc(text).item("foaf:Agent")), (0, 33, line));
        // The names of Table 2 are declared in every document.
        let text = "Ontology(\nAnnotationAssertion(rdfs:lab|\n)\n";
        assert!(
            at_doc(text)
                .item("rdfs:label")
                .additional_text_edits
                .is_none()
        );
        // A name declared with an IRI in error: no second declaration.
        let text =
            "Prefix(foaf:=<rel>)\nOntology(\nSubClassOf(<http://example.org/A> foaf:Ag|)\n)\n";
        assert!(
            at_doc(text)
                .item("foaf:Agent")
                .additional_text_edits
                .is_none()
        );
    }

    /// Two inputs of the chaos tests, reduced: a broken `Prefix(` whose
    /// recovery reads the rest as items, and one whose parentheses close at
    /// the end of the text. The declaration goes where the grammar reads
    /// declarations (here before the first token): applied, it declares the
    /// prefix and adds no error.
    #[test]
    fn a_declaration_goes_where_the_grammar_reads_declarations() {
        for text in [
            "Prefix(:x(<http://example.org/o>\nDeclaration(Class(:A))\n)=<http://example.org/>)\nOntology(<http://example.org/o>\nSubClassOf(:A foaf:Ag|)\n)\n",
            "Prefix( : = <@enhttp://example.org/>  (()\n\nOntology(\n  ClassAssertion( foaf:Ag| :Stewie )\n)))",
            "Prefix(ex:=<http://example.org/>)\nOntology(\nPrefix(more:=<http://example.org/more/>)\nSubClassOf(ex:A foaf:Ag|)\n)\n",
        ] {
            let at = at_doc(text);
            let item = at.item("foaf:Agent");
            let e = &item.additional_text_edits.as_ref().expect("a declaration")[0];
            let offset = at.a.offset(Encoding::Utf16, e.range.start).unwrap() as usize;
            let plain = text.replacen('|', "", 1);
            let after = format!("{}{}{}", &plain[..offset], e.new_text, &plain[offset..]);
            let re = Analysis::new(URI.into(), &after, Arc::default(), true);
            assert!(
                re.parsed.prefixes.iter().any(|p| p.name == "foaf"),
                "{after}"
            );
            let mut before: Vec<&str> = at.a.parsed.errors.iter().map(|e| e.message()).collect();
            for err in &re.parsed.errors {
                let i = before.iter().position(|m| *m == err.message());
                let i = i.unwrap_or_else(|| panic!("a new error {:?} in {after:?}", err.message()));
                before.swap_remove(i);
            }
        }
    }

    #[test]
    fn a_document_half_typed_is_read_from_its_tokens() {
        // Not closed, and the next axiom already written below.
        let cases = [
            (
                "SubClassOf(:Pump ObjectSomeValuesFrom(:feeds |\nDeclaration(Class(:B))",
                ":Pump",
                ":feeds",
            ),
            ("SubClassOf(:Pump ObjectSomeValuesFrom(|", ":feeds", ":Pump"),
            // An axiom broken off before: the next one is read alone.
            ("SubClassOf(:Pump \nClassAssertion(:Pump |", ":p1", ":Pump"),
            (
                "EquivalentClasses(:Pump ObjectIntersectionOf(:Pump ObjectHasValue(:feeds |",
                ":p1",
                ":feeds",
            ),
            // An annotated axiom: the annotation is passed.
            ("SubClassOf(Annotation(:note \"n\"@en) |", ":Pump", ":p1"),
            ("HasKey(:Pump (|", ":feeds", ":power"),
            ("HasKey(:Pump () (|", ":power", ":feeds"),
            ("DataSomeValuesFrom(:power |", ":power", ":Pump"),
            ("ObjectMinCardinality(1 |", ":feeds", ":Pump"),
        ];
        for (axiom, want, not) in cases {
            let labels = at_doc(&onto(axiom)).labels();
            assert!(
                labels.iter().any(|l| l == want),
                "{axiom}: {want} not in {labels:?}"
            );
            assert!(
                !labels.iter().any(|l| l == not),
                "{axiom}: {not} in {labels:?}"
            );
        }
        let labels = at_doc(&onto("DataSomeValuesFrom(:power |")).labels();
        assert!(labels.iter().any(|l| l == "xsd:string"), "{labels:?}");
        // Nothing in a string, a comment or a full IRI, or after a keyword
        // that waits for its `(`.
        for nothing in [
            "AnnotationAssertion(:note :Pump \"a pu|",
            "# Class: :Pu|",
            // The first of two comment lines.
            "# Class: :Pu|\n# more",
            "SubClassOf(:Pump <http://example.org/o#Pu|",
            "SubClassOf(:Pump ObjectSomeValuesFrom |",
            "AnnotationAssertion(:note :Pump \"x\"@e|",
        ] {
            let labels = at_doc(&onto(nothing)).labels();
            assert!(labels.is_empty(), "{nothing}: {labels:?}");
        }
    }

    #[test]
    fn the_terms_of_other_workspace_files_are_offered() {
        let turtle = "@prefix : <http://example.org/o#> .\n\
                      @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                      @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                      :Valve a owl:Class ; rdfs:label \"A valve\" .\n\
                      :drives a owl:ObjectProperty .\n\
                      :t1 a owl:Thing .\n";
        let other = "Prefix(:=<http://example.org/o#>)\nOntology(\nDeclaration(Class(:Tank))\n)\n";
        let others = [
            ("file:///w/parts.ttl", turtle),
            ("file:///w/more.ofn", other),
        ];
        let at = at(&onto("SubClassOf(:Pump :|)"), &others);
        let labels = at.labels();
        for want in [":Valve", ":Tank", ":Pump"] {
            assert!(labels.iter().any(|l| l == want), "{want} not in {labels:?}");
        }
        assert!(!labels.iter().any(|l| l == ":drives"), "{labels:?}");
        // With the label the workspace gives.
        assert_eq!(at.item(":Valve").detail.as_deref(), Some("A valve"));
        // An instance of owl:Thing is an individual.
        let labels = super::tests::at(&onto("ClassAssertion(:Pump |)"), &others).labels();
        assert!(labels.iter().any(|l| l == ":t1"), "{labels:?}");
        assert!(!labels.iter().any(|l| l == ":Valve"), "{labels:?}");
    }

    /// A1/A3/A3-10: with P OBO-style prefixes (`…/obo/P{i}_`) over N terms
    /// of `…/obo/`, a bare slot reads the terms once, not once per
    /// prefix: P and N doubled (P = 150, N = 6,000) take about twice the
    /// time. The best of seven runs each, at most 2.2 times plus a
    /// millisecond.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_completion_with_many_obo_prefixes_is_linear() {
        let time = |p: usize, n: usize| {
            let mut text = String::new();
            for i in 0..p {
                text.push_str(&format!(
                    "Prefix(p{i}:=<http://purl.obolibrary.org/obo/P{i}_>)\n"
                ));
            }
            text.push_str("Ontology(<http://example.org/o>\n");
            for j in 0..n {
                text.push_str(&format!("Declaration(Class(p{}:{j}))\n", j % p));
            }
            text.push_str("SubClassOf(p0:0 zz)\n)\n");
            let cursor = text.find(" zz)").unwrap() + 3;
            let a = Arc::new(Analysis::new(URI.into(), &text, Arc::default(), true));
            let mut k = Knowledge::default();
            k.set(URI, Source::Open, a.clone());
            let at = At {
                pos: a.position(Encoding::Utf16, cursor as u32),
                a,
                k,
            };
            let run = || {
                let start = std::time::Instant::now();
                let list = at.list(false);
                (start.elapsed(), list.items.len())
            };
            let (took, _) = (0..7).map(|_| run()).min().unwrap();
            took.as_secs_f64() * 1e3
        };
        let (small, large) = (time(150, 6_000), time(300, 12_000));
        assert!(
            large <= 2.2 * small + 1.0,
            "150 prefixes, 6,000 terms {small:.2} ms; 300 and 12,000 {large:.2} ms"
        );
    }

    /// B1/S5/S5b-5 (decision D7c): the project's prefixes (prefixes.ttl,
    /// the setting), which the server passes beside the document, are
    /// offered as the well-known ones are: the prefix, its namespace's
    /// terms, and on accept the `Prefix(…)` line. A declared name wins.
    #[test]
    fn a_project_prefix_is_offered_and_declared_on_accept() {
        let project: crate::syntax::PrefixMap = [
            ("ws".to_string(), "http://ws.example.org/".to_string()),
            (String::new(), "http://other.example.org/".to_string()),
        ]
        .into_iter()
        .collect();
        let ws = "@prefix ws: <http://ws.example.org/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\nws:Widget a owl:Class .\n";
        let items = |text: &str| {
            let at = at(text, &[("file:///w/ws.ttl", ws)]);
            match super::super::complete_with(
                &at.a,
                &at.k,
                Encoding::Utf16,
                at.pos,
                false,
                &project,
            ) {
                CompletionResponse::List(l) => l.items,
                CompletionResponse::Array(items) => items,
            }
        };
        let item = |text: &str, label: &str| {
            let items = items(text);
            let labels: Vec<_> = items.iter().map(|i| i.label.clone()).collect();
            items
                .into_iter()
                .find(|i| i.label == label)
                .unwrap_or_else(|| panic!("{label} not in {labels:?}"))
        };
        let head = "Prefix(:=<http://example.org/o#>)\nOntology(<http://example.org/o>\n";
        let line = "Prefix(ws:=<http://ws.example.org/>)\n";
        let widget = item(&format!("{head}Declaration(Class(ws:|\n)\n"), "ws:Widget");
        assert_eq!(added(&widget).2, line);
        // Typed without its colon, the prefix itself, with its line.
        let prefix = item(&format!("{head}Declaration(Class(w|\n)\n"), "ws:");
        assert_eq!(added(&prefix).2, line);
        // The document's `:` is not the project's.
        let own = items(&format!("{head}Declaration(Class(:|\n)\n"));
        assert!(
            own.iter().all(|i| i.additional_text_edits.is_none()),
            "{own:?}"
        );
    }

    /// A Functional document of about `bytes` bytes in the shape OWL API
    /// writes (the `large` of `src/ofn/tests.rs`, with neutral names):
    /// classes with labels, definitions, subclass axioms and, for one in
    /// four, an equivalence with a class expression.
    fn large(bytes: usize) -> String {
        let mut out = String::from(
            "Prefix(:=<http://example.org/o#>)\nPrefix(ex:=<http://example.org/>)\nPrefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)\n\nOntology(<http://example.org/o>\nDeclaration(ObjectProperty(ex:partOf))\n\n",
        );
        let mut i = 0u32;
        while out.len() < bytes {
            let c = format!("ex:C_{i:07}");
            let p = format!("ex:C_{:07}", i / 2);
            out.push_str(&format!(
                "# Class: {c} (number {i})\n\n\
                 AnnotationAssertion(Annotation(rdfs:seeAlso \"ref {i}\") rdfs:comment {c} \"A class, number {i}, with a \\\"quoted\\\" word.\")\n\
                 AnnotationAssertion(rdfs:label {c} \"Class number {i}\"@en)\n\
                 SubClassOf({c} {p})\n"
            ));
            if i.is_multiple_of(4) {
                out.push_str(&format!(
                    "EquivalentClasses({c} ObjectIntersectionOf({p} ObjectSomeValuesFrom(ex:partOf {p})))\n"
                ));
            }
            out.push_str(&format!("Declaration(Class({c}))\n\n"));
            i += 1;
        }
        out.push_str(")\n");
        out
    }

    /// A slot with more terms of its kind than the list holds: the keywords
    /// and the declared prefixes keep their places, the terms fill the
    /// rest, and the list says it is incomplete.
    #[test]
    fn in_a_large_ontology_the_keywords_and_prefixes_keep_their_places() {
        let base = large(200_000);
        let at = base.find("\nSubClassOf(").unwrap() + 1;
        let slot = at + base[at..].find(' ').unwrap() + 1;
        let text = format!("{}|{}", &base[..slot], &base[slot..]);
        let at = at_doc(&text);
        let list = at.list(false);
        let labels: Vec<_> = list.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels.len(), super::LIMIT);
        assert!(list.is_incomplete);
        for want in [
            "ObjectSomeValuesFrom",
            "ObjectIntersectionOf",
            "ex:",
            ":",
            "ex:C_0000001",
        ] {
            assert!(labels.contains(&want), "{want} not in {labels:?}");
        }
        // The classes first, the shortest first.
        assert_eq!(labels[..3], ["owl:Thing", "owl:Nothing", "ex:C_0000000"]);
    }

    /// Completion in the middle of a 1 MB Functional document, at the start
    /// of an axiom, in a class slot with nothing typed and after `ex:C_00`,
    /// against the analysis each keystroke in it costs (the parse and the
    /// mapping in full: a Functional document is not spliced). The context
    /// is read from the last axiom mapped whole, not from the start; the
    /// terms are the document's 3,134 classes, cut to the 200 shown. On an
    /// M-series laptop: the analysis 5-7 ms; completion 7-15 µs at the axiom
    /// and 0.35-0.75 ms in the class slot, 0.07-0.11 of the analysis with
    /// mimalloc or the system allocator alike.
    ///
    /// Each round times an analysis and then a completion, and each case is
    /// checked on the median of its rounds' ratios, as in
    /// `tests/jsonld_budget.rs`: a slow moment on a shared runner slows the
    /// two of a round alike (a macOS runner once timed one completion burst
    /// at 3.6x the one before it, against a single analysis). The bound is
    /// a quarter of the analysis, more than twice what is measured; a
    /// completion that analyses the document again is over one. The
    /// wall-clock bound only catches a completion gone badly wrong.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_completion_in_a_large_functional_document_is_a_fraction_of_its_analysis() {
        const ROUNDS: usize = 7;
        let base = large(1 << 20);
        let mid = base.len() / 2;
        let line = mid + base[mid..].find("\nSubClassOf(").unwrap() + 1;
        let slot = line + base[line..].find(' ').unwrap() + 1;
        let cases = [(line, ""), (slot, ""), (slot, "ex:C_00")];
        let median = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let mut report = Vec::new();
        for (at, typed) in cases {
            let text = format!("{}{typed}{}", &base[..at], &base[at..]);
            let mut ratios = Vec::new();
            let mut slowest = std::time::Duration::ZERO;
            for _ in 0..ROUNDS {
                let t = std::time::Instant::now();
                let a = Arc::new(Analysis::new(URI.into(), &text, Arc::default(), true));
                let analysis = t.elapsed();
                assert!(a.parsed.errors.is_empty() || !typed.is_empty());
                let mut k = Knowledge::default();
                k.set(URI, Source::Open, a.clone());
                let pos = a.position(Encoding::Utf16, (at + typed.len()) as u32);
                let t = std::time::Instant::now();
                let got = super::super::complete_in(&a, &k, Encoding::Utf16, pos, true);
                let completion = t.elapsed();
                ratios.push(completion.as_secs_f64() / analysis.as_secs_f64());
                slowest = slowest.max(completion);
                let CompletionResponse::List(list) = got else {
                    panic!("a list")
                };
                let labels: Vec<_> = list.items.iter().map(|i| i.label.as_str()).collect();
                let want = if at == line {
                    "SubClassOf"
                } else {
                    "ex:C_0000001"
                };
                assert!(labels.contains(&want), "{typed:?}: {labels:?}");
                assert!(list.items.len() <= super::LIMIT);
            }
            report.push((median(ratios), slowest));
        }
        let msg = format!(
            "{} bytes: completion / analysis, median of {ROUNDS} rounds, and the slowest completion: {report:.3?}",
            base.len()
        );
        eprintln!("{msg}");
        for (ratio, slowest) in &report {
            assert!(*ratio < 0.25, "{msg}");
            assert!(slowest.as_millis() < 200, "{msg}");
        }
    }
}
