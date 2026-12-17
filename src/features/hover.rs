//! Hover: what a term is, where it is described, and its label/comment.

use super::prefixes::{Binding, Naming, Scope, binding, vocabulary_name};
use crate::analysis::{Analysis, Encoding};
use crate::jsonld::source::Origin as DefOrigin;
use crate::knowledge::Knowledge;
use crate::reasoning::{HOVER_WAIT, Inferred, Names, NoProof, Origin, Shared, Shown, Types};
use crate::syntax::names::shorten;
use crate::syntax::{Form, Iri, PrefixMap, Syntax};
use crate::vocab::{TermKind, VOCABS};
use crate::workspace::uri_to_path;
use lsp_types::*;
use std::sync::Arc;
use std::time::Duration;

/// Inferred types a hover lists; the rest are counted.
const MAX_INFERRED: usize = 20;

pub fn hover(a: &Analysis, k: &Knowledge, enc: Encoding, pos: Position) -> Option<Hover> {
    hover_or_wait(a, k, enc, pos, None, HOVER_WAIT).0
}

/// [`hover`], and on a resource, with `reasoning` on, the types reasoning
/// infers for it after what [`hover`] says (see [`inferred`]); `reasoning`
/// holds the project's prefixes for `a` too, which the proofs are named
/// with after `a`'s own ([`Naming`]). When the proofs are still being
/// searched for after `patience`, also what ends when that search does
/// ([`Shared::search_ended`]): asked again then, the hover has them, or
/// starts their search.
pub(crate) fn hover_or_wait(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    reasoning: Option<(&Arc<Shared>, Arc<PrefixMap>)>,
    patience: Duration,
) -> (Option<Hover>, Option<crossbeam_channel::Receiver<()>>) {
    let mut wait = None;
    let hover = hover_with(a, k, enc, pos, reasoning, patience, &mut wait);
    (hover, wait)
}

fn hover_with(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    pos: Position,
    reasoning: Option<(&Arc<Shared>, Arc<PrefixMap>)>,
    patience: Duration,
    wait: &mut Option<crossbeam_channel::Receiver<()>>,
) -> Option<Hover> {
    let offset = a.offset(enc, pos)?;
    if let Some(h) = super::embedded::hover(a, k, enc, offset) {
        return h;
    }

    // On a prefix declaration's name: show the namespace.
    if let Some(p) = a
        .parsed
        .prefixes
        .iter()
        .find(|p| p.name_span.contains(offset))
    {
        return Some(md(
            format!("**{}:** → `<{}>`", p.name, p.iri),
            a.range(enc, p.name_span),
        ));
    }

    let r = a.ref_at(offset)?;
    // The prefix of a QName in RDF/XML is an XML namespace's, not a
    // declaration this document's prefixes hold. An OWL Functional or
    // OWL/XML document records no prefix uses (an undeclared one is an
    // `ofn-syntax` or `owx-syntax` error): its abbreviated IRI is the
    // term, as in RDF/XML.
    let prefixes_written = match a.parsed.syntax {
        Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads | Syntax::JsonLd => true,
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => false,
    };
    let text_label = match r.form {
        Form::PName { prefix_len } if prefixes_written => {
            // Cursor on the prefix part: describe the prefix.
            if offset <= r.span.start + prefix_len {
                let written = a
                    .text
                    .get(r.span.start as usize..(r.span.start + prefix_len) as usize)?;
                // A JSON-LD key can write the prefix with escapes: the name
                // is the one they decode to.
                let name = match a.parsed.syntax {
                    Syntax::JsonLd => crate::jsonld::json::value(written),
                    _ => written.into(),
                };
                let name = name.as_ref();
                // The binding in scope, as go-to-definition finds it.
                let (ns, origin) = match binding(a, name, offset, None)? {
                    Binding::Declared(p) => (p.iri.to_string(), "declared in this file".into()),
                    Binding::Context(id) => {
                        let d = a.source_index.definition(id);
                        let origin = match &d.origin {
                            DefOrigin::Document => "from the `@context` in this file".into(),
                            DefOrigin::File(url) | DefOrigin::Remote(url) => {
                                format!("from the `@context` of {url}")
                            }
                        };
                        (d.iri.as_deref()?.to_string(), origin)
                    }
                    Binding::PrefixFile(_) | Binding::Setting => (
                        a.external.get(name)?.clone(),
                        "from the project prefixes".into(),
                    ),
                };
                return Some(md(
                    format!("**{name}:** → `<{ns}>`  \n_{origin}_"),
                    a.range(enc, r.span),
                ));
            }
            None
        }
        Form::A => Some("a (rdf:type)".to_string()),
        // The text at an anchor is not the name: the label is the IRI's.
        Form::Iri | Form::PName { .. } | Form::Anchor => None,
    };
    let prefixes = Scope::at(a, r.span.start);
    let label = text_label.unwrap_or_else(|| short(&r.iri, &prefixes));
    let mut body = describe_iri(&r.iri, &label, k, &prefixes)?;
    if let Some((shared, project)) = reasoning {
        let types = shared.inferred_types(&r.iri, patience);
        if matches!(types, Types::Pending(_)) {
            *wait = shared.search_ended();
        }
        let naming = Naming::at(a, r.span.start, project);
        body.push_str(&inferred(types, shared.cut(), &r.iri, k, &naming));
    }
    Some(md(body, a.range(enc, r.span)))
}

/// The "Inferred" section of a hover on `iri`: each type reasoning infers
/// and no document asserts, with its proof folded under it; while a run is
/// writing the state, or the proofs are still being searched for, a line
/// that says so; and when the run's inferred types were read only up to
/// `cut` inferred triples, a note that the list may be incomplete. Empty
/// when there is nothing to add. IRIs are written by `naming`.
///
/// The closest types come first: those whose proofs have fewer steps, then
/// less depth, then by name. A step an earlier type's proof wrote is not
/// written again: a later proof refers to it ([`Shown`]).
///
/// A type whose proof rests on no triple of a document (an axiom, as
/// `dt-type1` types `xsd:integer` an `rdfs:Datatype`) says nothing of the
/// text: such types are named on one line after the others, without proofs.
fn inferred(types: Types, cut: Option<u64>, iri: &str, k: &Knowledge, naming: &Naming) -> String {
    let asserted = k.types(iri);
    let new = |class: &str| !asserted.iter().any(|t| &**t == class);
    let iri_name = |i: &str| naming.name(i);
    let place = |o: &Origin| place(&o.uri, o.imported_from.as_deref(), o.line);
    let names = Names {
        iri: &iri_name,
        place: &place,
    };
    let title = |class: &str| format!("**{}**", iri_name(class));
    let mut built_in = Vec::new();
    let (items, note): (Vec<String>, _) = match types {
        Types::Unknown => return String::new(),
        Types::Running => return "\n\n**Inferred:** _reasoning is running_".into(),
        Types::Proved(v) => {
            let mut listed: Vec<(&Inferred, String)> = Vec::new();
            for t in v.iter().filter(|t| new(&t.class)) {
                match &t.proof {
                    Ok(p) if !p.rests_on_documents() => built_in.push(iri_name(&t.class)),
                    _ => {
                        let title = title(&t.class);
                        listed.push((t, title));
                    }
                }
            }
            listed.sort_by_cached_key(|(t, title)| {
                let size = t
                    .proof
                    .as_ref()
                    .map_or((usize::MAX, usize::MAX), |p| p.size());
                (size, title.clone())
            });
            let mut shown = Shown::default();
            let written = listed.iter().enumerate().map(|(n, (t, title))| {
                match &t.proof {
                    // Not written, only counted.
                    _ if n >= MAX_INFERRED => String::new(),
                    Ok(p) => p.markdown(title, &names, &mut shown),
                    Err(NoProof::NotFound) => format!("- {title} · _no proof found_"),
                    Err(NoProof::Stopped) => {
                        format!("- {title} · _proof search stopped at its time limit_")
                    }
                }
            });
            (written.collect(), "")
        }
        Types::Pending(classes) => (
            classes
                .iter()
                .filter(|c| new(c))
                .map(|c| format!("- {}", title(c)))
                .collect(),
            "\n\n_The proof is still being worked out; hover again._",
        ),
    };
    let cut = cut.map(|n| {
        format!(
            "TurbOWL inferred more than {n} triples (`turtle.reasoning.maxTriples`): \
             only those were read, so this list may be incomplete."
        )
    });
    if items.is_empty() && built_in.is_empty() {
        return cut.map_or_else(String::new, |c| format!("\n\n**Inferred:** _{c}_"));
    }
    let more = items.len().saturating_sub(MAX_INFERRED);
    let mut lines = items[..items.len() - more].to_vec();
    if more > 0 {
        lines.push(format!("- _and {more} more_"));
    }
    if !built_in.is_empty() {
        built_in.sort();
        lines.push(format!(
            "- _From the built-in vocabulary:_ {}",
            built_in.join(", ")
        ));
    }
    let mut out = format!("\n\n**Inferred**\n\n{}", lines.join("\n"));
    out.push_str(note);
    if let Some(c) = cut {
        out.push_str(&format!("\n\n_{c}_"));
    }
    out
}

/// Line `line` (from 1) of the document at `uri`, as hover names it: a
/// cached import by the URL it came from (`imported_from`), `url:line`; a
/// workspace file as a link to the line, as editors open `#L<line>`; any
/// other document by its name.
pub(crate) fn place(uri: &str, imported_from: Option<&str>, line: u32) -> String {
    if let Some(origin) = imported_from {
        return format!("{origin}:{line}");
    }
    let file = file_label(uri);
    if uri.starts_with("file:") {
        format!("[{file}:{line}]({uri}#L{line})")
    } else {
        format!("{file}:{line}")
    }
}

/// The name of the document at `uri`: its file's name, else the URI.
pub(crate) fn file_label(uri: &str) -> String {
    uri_to_path(uri)
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .or_else(|| crate::workspace::file_uri_name(uri))
        .unwrap_or_else(|| uri.to_string())
}

/// `iri` as `prefix:local` with the document's prefixes, else with the
/// well-known vocabulary's prefix where `prefixes` leave that name free,
/// else `<iri>`.
pub(crate) fn short(iri: &str, prefixes: &PrefixMap) -> String {
    shorten(iri, prefixes)
        .or_else(|| vocabulary_name(iri, |name| prefixes.contains_key(name)))
        .unwrap_or_else(|| format!("<{iri}>"))
}

fn shorts(iris: &[Iri], prefixes: &PrefixMap) -> String {
    iris.iter()
        .map(|i| short(i, prefixes))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Markdown description of an IRI from the workspace and bundled vocabularies.
pub(crate) fn describe_iri(
    iri: &str,
    label: &str,
    k: &Knowledge,
    prefixes: &PrefixMap,
) -> Option<String> {
    let mut out = format!("**{label}**");
    let mut kind = None;
    let mut text_label = None;
    let mut comment = None;
    // A workspace file's `owl:deprecated true`, or the vocabulary's flag.
    let mut deprecated = k.deprecated_here(iri);
    // The vocabulary that has the term, not one that only owns the namespace.
    let mut vocabulary = None;

    if let Some((v, local)) = VOCABS.lookup(iri)
        && let Some(t) = v.term(local)
    {
        vocabulary = Some(v.prefix);
        kind = Some(match t.kind {
            TermKind::Class => "class",
            TermKind::Property => "property",
            TermKind::Individual => "individual",
        });
        if !t.label.is_empty() {
            text_label = Some(t.label.clone());
        }
        if !t.comment.is_empty() {
            comment = Some(t.comment.clone());
        }
        deprecated |= t.deprecated;
    }
    if deprecated {
        out.push_str(" ~~deprecated~~");
    }

    let mut defined_in: Vec<String> = k
        .descriptions(iri)
        .iter()
        .map(|d| {
            let a = d.analysis;
            let line = a.position(Encoding::Utf8, d.spans[0].start).line + 1;
            place(&a.uri, a.origin.as_deref(), line)
        })
        .collect();
    // A document's label and comment are text; the built-in vocabulary's
    // are written in Markdown.
    text_label = text_label.or_else(|| k.label(iri).filter(|l| *l != label).map(as_text));
    comment = comment.or_else(|| k.comment(iri).map(as_text));
    let types = k.types(iri);
    if !types.is_empty() {
        out.push_str(&format!(" · {}", shorts(&types, prefixes)));
    } else if let Some(k) = kind {
        out.push_str(&format!(" · {k}"));
    }
    out.push_str(&format!("  \n`<{iri}>`"));
    // On one line: a blank line or an outer space would end the bold.
    if let Some(l) = text_label
        && l != label
        && let l = l.split_whitespace().collect::<Vec<_>>().join(" ")
        && !l.is_empty()
    {
        out.push_str(&format!("\n\n**{l}**"));
    }
    if let Some(c) = comment {
        out.push_str(&format!("\n\n{c}"));
    }
    let (domains, ranges) = (k.domains(iri), k.ranges(iri));
    let mut dr = Vec::new();
    if !domains.is_empty() {
        dr.push(format!("Domain: {}", shorts(&domains, prefixes)));
    }
    if !ranges.is_empty() {
        dr.push(format!("Range: {}", shorts(&ranges, prefixes)));
    }
    if !dr.is_empty() {
        out.push_str(&format!("\n\n{}", dr.join(" · ")));
    }
    if !defined_in.is_empty() {
        defined_in.sort();
        defined_in.truncate(5);
        out.push_str(&format!("\n\n_Described in {}_", defined_in.join(", ")));
    } else if let Some(prefix) = vocabulary {
        out.push_str(&format!("\n\n_From the {prefix} vocabulary_"));
    }
    Some(out)
}

/// `text` (a label or a comment) as Markdown that shows it as written: a
/// backslash before each character that can start a construct, and before
/// the mark that makes a line a list item or a heading's underline; each
/// line end a `\n`, and an indent at most three spaces, short of code.
fn as_text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(text.len() + 8);
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let rest = line.trim_start_matches([' ', '\t']);
        out.push_str(&"   "[..(line.len() - rest.len()).min(3)]);
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let mark = match rest.as_bytes().get(digits) {
            Some(b'.' | b')') if digits > 0 => Some(digits),
            Some(b'-' | b'+' | b'=') if digits == 0 => Some(0),
            _ => None,
        };
        for (j, c) in rest.char_indices() {
            if Some(j) == mark || "\\`*_[]<>#|~!&".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}

pub(crate) fn md(value: String, range: Range) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: Some(range),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The IRI a name [`short`] gives reads back as: `<iri>`, or
    /// `prefix:local` under `prefixes`, or under the bundled vocabulary of
    /// that prefix when `prefixes` has no such name.
    fn read_back(name: &str, prefixes: &PrefixMap) -> String {
        if let Some(iri) = name.strip_prefix('<').and_then(|n| n.strip_suffix('>')) {
            return iri.to_string();
        }
        let (prefix, local) = name.split_once(':').expect(name);
        let ns = match prefixes.get(prefix) {
            Some(ns) => ns.as_str(),
            None => VOCABS.by_prefix(prefix).expect(name).namespace,
        };
        format!("{ns}{local}")
    }

    /// For random scopes over overlapping, shadowed and OBO-style
    /// namespaces (a fixed seed), [`short`] never gives two IRIs the same
    /// text, and the text reads back as the IRI.
    #[test]
    fn a_shown_name_reads_back_as_its_iri() {
        const NAMESPACES: [&str; 10] = [
            "http://xmlns.com/foaf/0.1/",
            "http://www.w3.org/2000/01/rdf-schema#",
            "http://www.w3.org/2004/02/skos/core#",
            "http://schema.org/",
            "https://schema.org/",
            "http://purl.org/dc/terms/",
            "http://example.org/",
            "http://example.org/a/",
            "http://purl.obolibrary.org/obo/GO_",
            "urn:x:",
        ];
        const NAMES: [&str; 9] = [
            "foaf", "rdfs", "skos", "schema", "dcterms", "ex", "a", "GO", "",
        ];
        const LOCALS: [&str; 12] = [
            "Person", "label", "name", "a:b", "0001", "x_y", "", "a b", "é", "-x", "a.", "Part:1",
        ];
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..2_000 {
            let prefixes: PrefixMap = (0..next(5))
                .map(|_| {
                    (
                        NAMES[next(NAMES.len())].into(),
                        NAMESPACES[next(NAMESPACES.len())].into(),
                    )
                })
                .collect();
            let mut shown: std::collections::HashMap<String, String> = Default::default();
            for ns in NAMESPACES {
                for local in LOCALS {
                    let iri = format!("{ns}{local}");
                    let name = short(&iri, &prefixes);
                    assert_eq!(
                        read_back(&name, &prefixes),
                        iri,
                        "{name} under {prefixes:?}"
                    );
                    if let Some(other) = shown.insert(name.clone(), iri.clone()) {
                        assert_eq!(other, iri, "{name} under {prefixes:?}");
                    }
                }
            }
        }
    }

    /// A1/A1/A1-07: the vocabulary's prefix writes an IRI only where the
    /// given prefixes do not bind that name to another namespace; with no
    /// such binding the vocabulary fallback still applies.
    #[test]
    fn a_shadowed_vocabulary_prefix_is_not_used() {
        let mine = PrefixMap::from_iter([("schema".into(), "http://example.org/s/".into())]);
        assert_eq!(
            short("http://schema.org/name", &mine),
            "<http://schema.org/name>"
        );
        assert_eq!(short("http://example.org/s/name", &mine), "schema:name");
        let none = PrefixMap::default();
        assert_eq!(
            short("http://www.w3.org/2000/01/rdf-schema#label", &none),
            "rdfs:label"
        );
        assert_eq!(short("http://schema.org/name", &none), "schema:name");
    }

    /// The prefix part of a JSON-LD compact IRI shows the prefix term of
    /// the context that holds there.
    #[test]
    fn hover_on_a_jsonld_prefix_shows_its_context_term() {
        let text = r#"{"@context":{"ex":"http://example.org/"},"ex:label":"x"}"#;
        let a = Analysis::new("file:///w/a.jsonld".into(), text, Arc::default(), true);
        let k = Knowledge::default();
        let at = a.position(Encoding::Utf8, text.find("ex:label").unwrap() as u32 + 1);
        let Some(Hover {
            contents: HoverContents::Markup(m),
            ..
        }) = hover(&a, &k, Encoding::Utf8, at)
        else {
            panic!("no hover");
        };
        assert_eq!(
            m.value,
            "**ex:** → `<http://example.org/>`  \n_from the `@context` in this file_"
        );
    }

    /// A prefix written with an escape is the decoded name's: its hover
    /// names the term, not the escape.
    #[test]
    fn hover_on_an_escaped_jsonld_prefix_shows_its_context_term() {
        let text = r#"{"@context":{"ex":"http://example.org/"},"\u0065x:label":"x"}"#;
        let a = Analysis::new("file:///w/a.jsonld".into(), text, Arc::default(), true);
        let k = Knowledge::default();
        let at = a.position(Encoding::Utf8, text.find(r"\u0065x").unwrap() as u32 + 1);
        let Some(Hover {
            contents: HoverContents::Markup(m),
            ..
        }) = hover(&a, &k, Encoding::Utf8, at)
        else {
            panic!("no hover");
        };
        assert_eq!(
            m.value,
            "**ex:** → `<http://example.org/>`  \n_from the `@context` in this file_"
        );
    }

    #[test]
    fn hover_names_the_url_a_cached_import_came_from() {
        let text = "\n<http://ex.com/x#T> a <http://www.w3.org/2002/07/owl#Class> .\n";
        let mut a = Analysis::new(
            "file:///cache/imports/0123456789abcdef.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            false,
        );
        a.origin = Some("http://ex.com/x".into());
        let mut k = Knowledge::default();
        k.add_external("import:http://ex.com/x", Arc::new(a));
        let md = describe_iri("http://ex.com/x#T", "T", &k, &PrefixMap::default()).unwrap();
        assert!(md.contains("_Described in http://ex.com/x:2_"), "{md}");
        assert!(!md.contains("0123456789abcdef"), "{md}");
    }

    #[test]
    fn the_inferred_section_says_what_reasoning_has_and_skips_asserted_types() {
        let text = "<http://example.org/rex> a <http://example.org/Dog> .\n";
        let a = Analysis::new("file:///w/a.ttl".into(), text, Arc::default(), false);
        let mut k = Knowledge::default();
        k.set(
            "file:///w/a.ttl",
            crate::knowledge::Source::Open,
            Arc::new(a),
        );
        let ex = |l: &str| format!("http://example.org/{l}");
        let prefixes = PrefixMap::from_iter([("ex".to_string(), ex(""))]);
        let a = Analysis::new("file:///w/a.ttl".into(), text, Arc::default(), false);
        let naming = Naming::at(&a, 0, Arc::new(prefixes));
        let section = |t: Types| inferred(t, None, &ex("rex"), &k, &naming);
        assert_eq!(section(Types::Unknown), "");
        assert_eq!(section(Types::Proved(Default::default())), "");
        assert_eq!(
            section(Types::Running),
            "\n\n**Inferred:** _reasoning is running_"
        );
        // A type a document asserts is not inferred news, though the last
        // run, older than the text, inferred it.
        assert_eq!(
            section(Types::Pending(vec![ex("Animal"), ex("Dog")])),
            "\n\n**Inferred**\n\n- **ex:Animal**\n\n\
             _The proof is still being worked out; hover again._"
        );
        assert_eq!(section(Types::Pending(vec![ex("Dog")])), "");
        let many = (0..25).map(|i| ex(&format!("C{i:02}"))).collect();
        let md = section(Types::Pending(many));
        assert!(
            md.contains("- **ex:C19**\n- _and 5 more_\n\n_The proof"),
            "{md}"
        );
        assert!(!md.contains("ex:C20"), "{md}");
        let none = section(Types::Proved(Arc::new(vec![crate::reasoning::Inferred {
            class: ex("Animal"),
            proof: Err(crate::reasoning::NoProof::NotFound),
        }])));
        assert_eq!(
            none,
            "\n\n**Inferred**\n\n- **ex:Animal** · _no proof found_"
        );
        let stopped = section(Types::Proved(Arc::new(vec![crate::reasoning::Inferred {
            class: ex("Animal"),
            proof: Err(crate::reasoning::NoProof::Stopped),
        }])));
        assert_eq!(
            stopped,
            "\n\n**Inferred**\n\n- **ex:Animal** · _proof search stopped at its time limit_"
        );
        // The run read its inferred types only up to the limit.
        let cut = |t: Types| inferred(t, Some(1000), &ex("rex"), &k, &naming);
        let note = "TurbOWL inferred more than 1000 triples (`turtle.reasoning.maxTriples`): \
                    only those were read, so this list may be incomplete.";
        assert_eq!(
            cut(Types::Pending(vec![ex("Animal")])),
            format!(
                "\n\n**Inferred**\n\n- **ex:Animal**\n\n\
                 _The proof is still being worked out; hover again._\n\n_{note}_"
            )
        );
        assert_eq!(
            cut(Types::Proved(Default::default())),
            format!("\n\n**Inferred:** _{note}_")
        );
        assert_eq!(cut(Types::Running), section(Types::Running));
        assert_eq!(cut(Types::Unknown), "");
    }

    #[test]
    fn labels_and_comments_are_text_not_markdown() {
        for c in "\\`*_[]<>#|~!&".chars() {
            assert_eq!(as_text(&format!("a{c}b")), format!("a\\{c}b"), "{c}");
        }
        for (line, escaped) in [
            ("- x", "\\- x"),
            ("+ x", "\\+ x"),
            ("  * x", "  \\* x"),
            ("1. x", "1\\. x"),
            ("12) x", "12\\) x"),
            ("===", "\\==="),
            ("---", "\\---"),
            ("# h", "\\# h"),
            ("> q", "\\> q"),
            ("Assets fill positions.", "Assets fill positions."),
            (
                "Pumps 1. and 2) - see x + y = z",
                "Pumps 1. and 2) - see x + y = z",
            ),
        ] {
            assert_eq!(
                as_text(&format!("first\n{line}")),
                format!("first\n{escaped}")
            );
        }
    }

    /// Neon review of PR 12, finding 2: a line that a lone `\r` starts, an
    /// indent that would make code, and a label with outer or inner blank
    /// space stay text.
    #[test]
    fn labels_and_comments_stay_text_in_any_shape() {
        for (text, escaped) in [
            ("first\r- x", "first\n\\- x"),
            ("first\r\n- x", "first\n\\- x"),
            ("first\n\n    a_b", "first\n\n   a\\_b"),
            ("first\n\n\ta_b", "first\n\n a\\_b"),
        ] {
            assert_eq!(as_text(text), escaped, "{text:?}");
        }
        let md = |label: &str| {
            let text = format!(
                "<http://ex.com/x#T> <http://www.w3.org/2000/01/rdf-schema#label> \"\"\"{label}\"\"\" .\n"
            );
            let a = Analysis::new("file:///work/onto.ttl".into(), &text, Arc::default(), false);
            let mut k = Knowledge::default();
            k.set(
                "file:///work/onto.ttl",
                crate::knowledge::Source::Disk,
                Arc::new(a),
            );
            describe_iri("http://ex.com/x#T", "T", &k, &PrefixMap::default()).unwrap()
        };
        assert!(
            md("  spaced  out ").contains("\n\n**spaced out**"),
            "{}",
            md("  spaced  out ")
        );
        assert!(
            md("one\n\ntwo").contains("\n\n**one two**"),
            "{}",
            md("one\n\ntwo")
        );
        assert!(
            !md("   ").contains("**\n") && !md("   ").contains("****"),
            "{}",
            md("   ")
        );
    }

    #[test]
    fn hover_says_an_own_deprecated_term_is_deprecated() {
        let text = "<http://ex.com/x#T> <http://www.w3.org/2002/07/owl#deprecated> true .\n";
        let a = Analysis::new(
            "file:///work/onto.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            false,
        );
        let mut k = Knowledge::default();
        k.set(
            "file:///work/onto.ttl",
            crate::knowledge::Source::Disk,
            Arc::new(a),
        );
        let md = describe_iri("http://ex.com/x#T", "T", &k, &PrefixMap::default()).unwrap();
        assert!(md.starts_with("**T** ~~deprecated~~"), "{md}");
        // An import's deprecation is not the workspace's.
        let mut k = Knowledge::default();
        let a = Analysis::new("file:///c.ttl".into(), text, Arc::default(), false);
        k.add_external("import:http://ex.com/x", Arc::new(a));
        let md = describe_iri("http://ex.com/x#T", "T", &k, &PrefixMap::default()).unwrap();
        assert!(!md.contains("deprecated"), "{md}");
    }

    #[test]
    fn the_vocabulary_line_is_for_a_term_the_vocabulary_has() {
        let rdfs = "http://www.w3.org/2000/01/rdf-schema#";
        let md = |iri: &str, label: &str| {
            describe_iri(iri, label, &Knowledge::default(), &PrefixMap::default()).unwrap()
        };
        let label = md(&format!("{rdfs}label"), "rdfs:label");
        assert!(label.contains("_From the rdfs vocabulary_"), "{label}");
        let typo = md(&format!("{rdfs}lable"), "rdfs:lable");
        assert!(!typo.contains("vocabulary"), "{typo}");
        // A container membership property: no list holds it, the lookup does.
        let member = md(&format!("{}_3", crate::syntax::RDF), "rdf:_3");
        assert!(member.starts_with("**rdf:_3** · property"), "{member}");
        assert!(member.contains("RDF Schema"), "{member}");
        assert!(member.contains("_From the rdf vocabulary_"), "{member}");
    }

    #[test]
    fn hover_links_a_workspace_description_to_its_line() {
        let text = "\n<http://ex.com/x#T> a <http://www.w3.org/2002/07/owl#Class> .\n";
        let a = Analysis::new(
            "file:///work/my%20onto.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            false,
        );
        let mut k = Knowledge::default();
        k.add_external("file:///work/my%20onto.ttl", Arc::new(a));
        let md = describe_iri("http://ex.com/x#T", "T", &k, &PrefixMap::default()).unwrap();
        assert!(
            md.contains("_Described in [my onto.ttl:2](file:///work/my%20onto.ttl#L2)_"),
            "{md}"
        );
    }

    #[test]
    fn hover_in_a_shacl_query() {
        use crate::syntax::Span;
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    @prefix ex: <http://example.com/> .\n\
                    ex:P sh:declare [ sh:prefix \"my\" ; sh:namespace \"http://example.com/my#\" ] .\n\
                    ex:S sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { $this ex:p \\\"a\\\" ; my:q ?v }\" ] .\n";
        let a = Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        );
        let at = text.find("my:q").unwrap() as u32;
        let h = hover(
            &a,
            &Knowledge::default(),
            Encoding::Utf16,
            a.position(Encoding::Utf16, at + 1),
        )
        .expect("a hover on the prefix");
        let HoverContents::Markup(m) = &h.contents else {
            panic!()
        };
        assert!(m.value.contains("<http://example.com/my#>"), "{}", m.value);
        assert_eq!(
            h.range,
            Some(a.range(Encoding::Utf16, Span::new(at, at + 4)))
        );
    }

    #[test]
    fn hover_and_definition_agree_on_the_declaration_in_scope() {
        let text = "@prefix ex: <http://a/> .\nex:x ex:p ex:o .\n@prefix ex: <http://b/> .\nex:y ex:p ex:o .\n";
        let external: PrefixMap =
            PrefixMap::from_iter([("ex".to_string(), "http://ext/".to_string())]);
        let a = Analysis::new("file:///w/doc.ttl".into(), text, Arc::new(external), true);
        let k = Knowledge::default();
        let at = |needle: &str| a.position(Encoding::Utf16, text.find(needle).unwrap() as u32 + 1);
        let hover_text = |needle: &str| {
            let h = hover(&a, &k, Encoding::Utf16, at(needle)).unwrap();
            let HoverContents::Markup(m) = h.contents else {
                panic!()
            };
            m.value
        };
        for (needle, ns, line) in [("ex:x", "http://a/", 0), ("ex:y", "http://b/", 2)] {
            let defs =
                crate::features::navigation::definition(&a, &k, Encoding::Utf16, at(needle), None);
            assert_eq!(defs.len(), 1, "{needle}");
            assert_eq!(defs[0].range.start.line, line, "{needle}");
            let md = hover_text(needle);
            assert!(md.contains(&format!("<{ns}>")), "{needle}: {md}");
            assert!(md.contains("declared in this file"), "{needle}: {md}");
        }
    }

    #[test]
    fn a_prefix_used_above_its_declaration_comes_from_outside() {
        let text = "ex:x ex:p ex:o .\n@prefix ex: <http://b/> .\n";
        let external: PrefixMap =
            PrefixMap::from_iter([("ex".to_string(), "http://ext/".to_string())]);
        let a = Analysis::new("file:///w/doc.ttl".into(), text, Arc::new(external), true);
        let pos = a.position(Encoding::Utf16, 1);
        let h = hover(&a, &Knowledge::default(), Encoding::Utf16, pos).unwrap();
        let HoverContents::Markup(m) = h.contents else {
            panic!()
        };
        assert!(m.value.contains("<http://ext/>"), "{}", m.value);
        assert!(m.value.contains("from the project prefixes"), "{}", m.value);
        let defs = crate::features::navigation::definition(
            &a,
            &Knowledge::default(),
            Encoding::Utf16,
            pos,
            None,
        );
        assert!(defs.is_empty(), "{defs:?}");
    }

    /// Hover works in RDF/XML at an anchor, and the prefix of a QName there
    /// is part of its IRI: the hover is the term's, never a Turtle prefix's.
    #[test]
    fn hover_in_rdfxml_is_the_term_s() {
        use crate::features::rdfxml_fixture as fx;
        use crate::knowledge::Source;
        let uri = "file:///w/onto.owl";
        let class = "http://example.org/A";
        for a in [fx::read(uri), fx::written(uri, fx::TURTLE)] {
            let a = Arc::new(a);
            let mut k = Knowledge::default();
            k.set(uri, Source::Open, a.clone());
            for r in a.refs_of(class) {
                if a.ref_at(r.span.start).is_none_or(|at| at.iri != class) {
                    continue;
                }
                for offset in [r.span.start, r.span.start + 1] {
                    let at = a.position(Encoding::Utf8, offset);
                    let h = hover(&a, &k, Encoding::Utf8, at);
                    let HoverContents::Markup(m) = h.unwrap().contents else {
                        panic!("markup")
                    };
                    assert!(m.value.contains("A thing"), "{offset}: {}", m.value);
                }
            }
        }
    }
}
