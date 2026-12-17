//! The completion oracle: every item offered, accepted with its additional
//! edits, keeps the document readable. One small valid document per syntax
//! (JSON-LD is in `tests/chaos.rs`), with the cursor at every character
//! boundary of the whole document and at the end of each of its prefixes
//! cut at a token boundary. For each item:
//!
//! 1. its edits do not overlap and are inside the text;
//! 2. the text outside them is byte for byte the same, and the item's own
//!    edit holds the cursor;
//! 3. the result has no kind of error that the same text with a neutral
//!    placeholder over the item's edit does not have (the placeholders the
//!    syntax allows best there: a name, an IRI or a literal);
//! 4. a term item (it carries `data.iri`) reads back as that IRI where it
//!    was written, and a keyword item lexes as that keyword.
//!
//! Each syntax prints how many items it accepted and how many it read
//! back; none of them may be 0, but in N-Triples and N-Quads, which offer
//! nothing. The allowances are named where they apply.

use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionParams, CompletionResponse, Position,
    TextDocumentIdentifier, TextDocumentPositionParams, TextEdit,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use turtle_lsp::analysis::{Analysis, Encoding, SparqlAnalysis};
use turtle_lsp::features::completion::complete;
use turtle_lsp::knowledge::{Knowledge, Source};
use turtle_lsp::sparql::Level;
use turtle_lsp::sparql::features::{completion, term_references};
use turtle_lsp::sparql::lexer::{TokenKind, tokenize as sparql_tokens};
use turtle_lsp::syntax::lexer::{Kind, tokenize};
use turtle_lsp::syntax::{PrefixMap, Severity, Syntax};

const ENC: Encoding = Encoding::Utf16;

/// The terms the workspace describes, beside the document.
const VOCAB: &str = "@prefix ex: <http://example.org/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
ex:Pump a owl:Class .
ex:Hose a owl:Class .
ex:feeds a owl:ObjectProperty .
ex:label a owl:DatatypeProperty .
";

const TURTLE: &str = r#"@prefix ex: <http://example.org/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
# a pump and its parts
ex:Pump a rdfs:Class ;
    rdfs:label "pump"@en ;
    ex:parts ( ex:Valve ex:Hose ) .
<< ex:Pump ex:feeds ex:Hose >> ex:since 2020 .
ex:Valve ex:feeds ex:Hose {| ex:by ex:Pump |} .
"#;

const TRIG: &str = r#"PREFIX ex: <http://example.org/>
# two graphs
ex:g { ex:Pump ex:feeds ex:Hose ; ex:label "p" . }
GRAPH ex:h { ex:Hose ex:parts ( ex:Valve ) . << ex:Hose ex:feeds ex:Valve >> ex:since 2020 . }
"#;

const NTRIPLES: &str = r#"# parts
<http://example.org/Pump> <http://example.org/feeds> <http://example.org/Hose> .
<http://example.org/Pump> <http://www.w3.org/2000/01/rdf-schema#label> "pump"@en .
_:r <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies> <<( <http://example.org/Pump> <http://example.org/feeds> <http://example.org/Hose> )>> .
"#;

const NQUADS: &str = r#"# parts
<http://example.org/Pump> <http://example.org/feeds> <http://example.org/Hose> <http://example.org/g> .
<http://example.org/Pump> <http://www.w3.org/2000/01/rdf-schema#label> "pump"@en .
"#;

const RDFXML: &str = r#"<?xml version="1.0"?>
<!DOCTYPE rdf:RDF [<!ENTITY ex "http://example.org/">]>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
    xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#" xmlns:ex="http://example.org/">
  <!-- a pump -->
  <rdfs:Class rdf:about="&ex;Pump">
    <rdfs:label xml:lang="en">pump <!-- split --> unit</rdfs:label>
    <ex:parts rdf:parseType="Collection">
      <rdf:Description rdf:about="&ex;Valve"/>
    </ex:parts>
    <ex:feeds rdf:resource="http://example.org/Hose" />
  </rdfs:Class>
  <rdf:Description rdf:about="http://example.org/q?a=1&amp;b#Car" xml:base="http://example.org/shop/">
    <ex:feeds rdf:resource="parts#Valve"/>
    <ex:says rdf:parseType="Triple">
      <rdf:Description rdf:about="&ex;Pump"><ex:feeds rdf:resource="&ex;Hose"/></rdf:Description>
    </ex:says>
  </rdf:Description>
</rdf:RDF>
"#;

const OWLXML: &str = r#"<?xml version="1.0"?>
<!DOCTYPE Ontology [<!ENTITY ex "http://example.org/">]>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/o">
  <Prefix name="ex" IRI="http://example.org/"/>
  <!-- classes -->
  <Declaration><Class IRI="&ex;Pump"/></Declaration>
  <SubClassOf><Class abbreviatedIRI="ex:Pump"/><Class IRI="http://example.org/Machine" /></SubClassOf>
  <AnnotationAssertion><AnnotationProperty IRI="http://www.w3.org/2000/01/rdf-schema#label"/><IRI>http://example.org/<!-- c -->Pump</IRI><Literal xml:lang="en">pump</Literal></AnnotationAssertion>
  <Declaration><Class IRI="http://example.org/q?a=1&amp;b#Pulley"/></Declaration>
  <SubClassOf xml:base="http://example.org/shop/"><Class IRI="parts#Valve"/><Class abbreviatedIRI="ex:Pump"/></SubClassOf>
</Ontology>
"#;

const FUNCTIONAL: &str = r#"Prefix(:=<http://example.org/>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)
# pumps
Ontology(<http://example.org/o>
  Declaration(Class(:Pump))
  SubClassOf(:Pump ObjectSomeValuesFrom(:feeds :Hose))
  AnnotationAssertion(rdfs:label :Pump "pump"@en)
)
"#;

const QUERY: &str = r#"PREFIX ex: <http://example.org/>
# pumps
SELECT ?s (COUNT(?o) AS ?n) WHERE {
  ?s a ex:Pump ; ex:parts/ex:feeds* ?o .
  OPTIONAL { ?o ex:label "x" }
  GRAPH ?g { ?s ex:feeds ( ?o ) }
  FILTER NOT EXISTS { ?o a ex:Hose }
  << ?s ex:feeds ?o >> ex:since ?y .
} GROUP BY ?s ORDER BY DESC(?n)
"#;

const UPDATE: &str = r#"PREFIX ex: <http://example.org/>
# pumps
INSERT DATA { ex:Pump ex:feeds ex:Hose } ;
DELETE { ?s ex:feeds ?o } INSERT { ?s ex:drives ?o } WHERE { ?s ex:feeds ?o }
"#;

/// Which reader a document goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lang {
    Rdf(Syntax),
    Sparql,
}

/// A text read the way its editor reads it.
enum Read {
    Rdf(Box<Analysis>, String),
    /// The analysis keeps its text private: the oracle keeps a copy.
    Sparql(Box<SparqlAnalysis>, String),
}

impl Read {
    fn new(lang: Lang, uri: &str, text: &str) -> Read {
        match lang {
            Lang::Rdf(s) => Read::Rdf(
                Box::new(Analysis::with_syntax(
                    uri.into(),
                    text,
                    Arc::default(),
                    true,
                    s,
                )),
                text.into(),
            ),
            Lang::Sparql => Read::Sparql(
                Box::new(SparqlAnalysis::new(uri.into(), text, Arc::default())),
                text.into(),
            ),
        }
    }

    fn position(&self, offset: usize) -> Position {
        match self {
            Read::Rdf(a, _) => a.position(ENC, offset as u32),
            Read::Sparql(q, _) => q.position(ENC, offset as u32),
        }
    }

    fn offset(&self, pos: Position) -> Option<usize> {
        match self {
            Read::Rdf(a, _) => a.offset(ENC, pos),
            Read::Sparql(q, _) => q.offset(ENC, pos),
        }
        .map(|o| o as usize)
    }

    fn items(&self, k: &Knowledge, offset: usize) -> Vec<CompletionItem> {
        let pos = self.position(offset);
        let response = match self {
            Read::Rdf(a, _) => Some(complete(a, k, ENC, pos)),
            Read::Sparql(q, _) => {
                let params = CompletionParams {
                    text_document_position: TextDocumentPositionParams {
                        text_document: TextDocumentIdentifier {
                            uri: q.uri.parse().unwrap(),
                        },
                        position: pos,
                    },
                    work_done_progress_params: Default::default(),
                    partial_result_params: Default::default(),
                    context: None,
                };
                completion(q, k, ENC, &params)
            }
        };
        match response {
            Some(CompletionResponse::Array(v)) => v,
            Some(CompletionResponse::List(l)) => l.items,
            None => Vec::new(),
        }
    }

    /// The kinds of the errors that start before byte `until` and end at
    /// or before byte `within`: syntax errors, and in SPARQL every error.
    /// Not counted: that the XML element whose start tag holds byte `at`
    /// needs an attribute (an element name is written alone, and its
    /// attributes are typed one by one).
    fn errors(&self, until: usize, at: usize, within: usize) -> Vec<String> {
        let counted = |start: u32, end: u32| start < until as u32 && end as usize <= within;
        match self {
            Read::Rdf(a, text) => {
                let typed = |start: usize| {
                    start <= at && text.get(start..at).is_some_and(|t| !t.contains('>'))
                };
                let e = a.parsed.errors.iter();
                e.filter(|e| e.severity == Severity::Error && counted(e.span.start, e.span.end))
                    .filter(|e| {
                        !(e.message().contains("> needs the attribute")
                            && typed(e.span.start as usize))
                    })
                    .map(|e| kind(e.message()))
                    .collect()
            }
            Read::Sparql(q, text) => {
                let doc =
                    turtle_lsp::sparql::Document::parse(text, &PrefixMap::default(), Some(&q.uri));
                let d = doc.diagnostics().iter();
                d.filter(|d| d.level == Level::Error && counted(d.span.start, d.span.end))
                    .map(|d| kind(&d.message))
                    .collect()
            }
        }
    }

    /// What the text reads at byte `at`: `Some(true)` the term `iri`,
    /// `Some(false)` another term, `None` no term.
    fn reads(&self, at: usize, iri: &str) -> Option<bool> {
        match self {
            Read::Rdf(a, _) => {
                let at = at as u32;
                let mut found = None;
                for r in &a.parsed.refs {
                    if r.span.start <= at && (at < r.span.end || r.span.start == at) {
                        let read = r.iri.as_str();
                        let same = read == iri || is_li(iri, read);
                        found = Some(found.unwrap_or(false) || same);
                    }
                }
                found
            }
            Read::Sparql(q, text) => {
                let q = Arc::new(SparqlAnalysis::new(q.uri.clone(), text, Arc::default()));
                let start = self.position(at);
                let uses = term_references(iri, true, std::slice::from_ref(&q), ENC);
                if uses.iter().any(|l| l.range.start == start) {
                    return Some(true);
                }
                let term = sparql_tokens(text).into_iter().any(|t| {
                    t.span.start as usize == at
                        && matches!(t.kind, TokenKind::Iri | TokenKind::PName)
                });
                term.then_some(false)
            }
        }
    }
}

/// `written`, an attribute-name item's `attr=""`, with a value the
/// attribute takes: an IRI, a name, a `parseType`, a language tag, or a
/// literal (as `tests/chaos.rs` writes it).
fn with_value(written: &str) -> String {
    let empty = |q: &'static str| written.strip_suffix(q).map(|n| (n, &q[..1]));
    let Some((name, quote)) = empty("\"\"").or_else(|| empty("''")) else {
        return written.to_string();
    };
    let attr = name.trim_end_matches('=');
    let value = match attr.rsplit(':').next().unwrap_or(attr) {
        "about" | "resource" | "datatype" | "type" | "IRI" | "datatypeIRI" | "ontologyIRI"
        | "versionIRI" | "base" | "facet" => "http://example.org/x",
        // The prefix the documents declare.
        "abbreviatedIRI" => "ex:x",
        "ID" | "nodeID" | "name" => "zz",
        "parseType" => "Resource",
        "lang" => "en",
        "cardinality" => "1",
        _ => "x",
    };
    format!("{name}{quote}{value}{quote}")
}

/// An error message without what it quotes (`'…'`, `"…"`, `<…>`): the
/// kind of error, the same for an item and a placeholder in one place.
fn kind(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut chars = message.chars();
    while let Some(c) = chars.next() {
        out.push(c);
        let close = match c {
            '\'' | '"' => c,
            '<' => '>',
            _ => continue,
        };
        out.push('_');
        for d in chars.by_ref() {
            if d == close {
                out.push(d);
                break;
            }
        }
    }
    out
}

const DESCRIPTION: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#Description";

/// `rdf:li` is read as `rdf:_1`, `rdf:_2`, … in its place.
fn is_li(offered: &str, read: &str) -> bool {
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    offered == format!("{RDF}li")
        && read
            .strip_prefix(RDF)
            .and_then(|l| l.strip_prefix('_'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The neutral texts a user might type in an item's place, by syntax: a
/// name, an IRI, a literal.
fn placeholders(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::Rdf(Syntax::Turtle | Syntax::TriG) => &["ex:zz", "<http://example.org/zz>", "\"zz\""],
        Lang::Rdf(Syntax::RdfXml) => &["ex:zz", "http://example.org/zz", "zz"],
        Lang::Rdf(Syntax::OwlXml) => &["Class", "http://example.org/zz", "ex:zz", "zz"],
        Lang::Rdf(_) => &[":zz", "<http://example.org/zz>", "\"zz\""],
        Lang::Sparql => &["?zz", "ex:zz", "<http://example.org/zz>", "\"zz\""],
    }
}

/// The end of what an edit that ends at `end` of `text` meets: the next
/// word after it, white space skipped. An item may leave what comes later
/// to be typed (a keyword's operands, a value), as a placeholder would.
fn window(text: &str, end: usize) -> usize {
    let rest = &text[end..];
    let word = rest.trim_start();
    let skipped = rest.len() - word.len();
    end + skipped + word.find(char::is_whitespace).unwrap_or(word.len())
}

#[derive(Default, Debug)]
struct Counts {
    completions: usize,
    /// Completions with an item.
    offered: usize,
    accepted: usize,
    terms_read: usize,
    terms_unread: usize,
    keywords_lexed: usize,
    /// Prefix items, checked with a local name after them.
    prefixes: usize,
    failures: Vec<String>,
}

/// `edits` applied to `text` (offsets from `read`), checking properties 1
/// and 2; `Err` names the broken one.
fn apply(read: &Read, text: &str, edits: &[TextEdit]) -> Result<String, String> {
    let mut spans = Vec::new();
    for e in edits {
        match (read.offset(e.range.start), read.offset(e.range.end)) {
            (Some(s), Some(t)) if s <= t && t <= text.len() => spans.push((s, t, &*e.new_text)),
            _ => return Err(format!("an edit outside the text: {e:?}")),
        }
    }
    spans.sort_by_key(|s| (s.0, s.1));
    if let Some(w) = spans.windows(2).find(|w| w[0].1 > w[1].0) {
        return Err(format!("overlapping edits {:?} and {:?}", w[0], w[1]));
    }
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for (s, t, new) in &spans {
        out.push_str(&text[at..*s]);
        out.push_str(new);
        at = *t;
    }
    out.push_str(&text[at..]);
    // Property 2: outside the edits, the text is the same.
    let mut back = 0;
    let mut kept = 0;
    for (s, t, new) in &spans {
        if out[back..back + (s - kept)] != text[kept..*s] {
            return Err(format!("text before the edit at {s} changed"));
        }
        back += (s - kept) + new.len();
        kept = *t;
    }
    if out[back..] != text[kept..] {
        return Err("text after the last edit changed".into());
    }
    Ok(out)
}

/// The error kinds of each placeholder, by the item's edit range and how
/// it is checked (it extends the word, it reaches the next word, it is an
/// attribute).
type Neutral = HashMap<(usize, usize, bool, bool, bool), Vec<Vec<String>>>;

/// Every item at `offset` of `text`, accepted, checked; what breaks a
/// property goes to `n.failures`.
fn check_at(
    lang: Lang,
    uri: &str,
    text: &str,
    offset: usize,
    k: &Knowledge,
    n: &mut Counts,
    cut: bool,
) {
    let read = Read::new(lang, uri, text);
    let items = read.items(k, offset);
    n.completions += 1;
    n.offered += usize::from(!items.is_empty());
    let mut neutral = Neutral::new();
    for item in &items {
        let label = &item.label;
        let line = |t: &str, at: usize| {
            let from = t[..at].rfind('\n').map_or(0, |i| i + 1);
            let to = t[at..].find('\n').map_or(t.len(), |i| at + i);
            t[from..to].to_string()
        };
        let mut fail = |m: String, t: &str, at: usize| {
            n.failures
                .push(format!("at {offset} {label:?}: {m}\n    {:?}", line(t, at)));
        };
        let main = match &item.text_edit {
            Some(lsp_types::CompletionTextEdit::Edit(e)) => e.clone(),
            Some(lsp_types::CompletionTextEdit::InsertAndReplace(e)) => {
                TextEdit::new(e.replace, e.new_text.clone())
            }
            None => {
                fail("no text edit".into(), text, offset);
                continue;
            }
        };
        let (s, t) = (
            read.offset(main.range.start).unwrap(),
            read.offset(main.range.end).unwrap(),
        );
        // Property 2: the item's own edit holds the cursor.
        if !(s <= offset && offset <= t) {
            fail(
                format!("its edit {s}..{t} does not hold the cursor"),
                text,
                offset,
            );
            continue;
        }
        // A prefix item (`owl:`) is half a name: it is checked with a local
        // name typed after it, as the user goes on.
        // In a prefix declaration it is the whole label.
        let before = text[..s].trim_end().to_ascii_lowercase();
        let declared = ["@prefix", "prefix", "prefix("]
            .iter()
            .any(|d| before.ends_with(d));
        let prefix = main.new_text.ends_with(':') && !declared;
        let mut main = main;
        if prefix {
            main.new_text.push_str("zz");
        }
        // An attribute name is written `attr=""`: it is checked with a
        // value written in, as the user goes on to type one, against the
        // tag without it.
        let attribute = item.kind == Some(CompletionItemKind::FIELD);
        if attribute {
            main.new_text = with_value(&main.new_text);
        }
        let mut edits = vec![main.clone()];
        edits.extend(item.additional_text_edits.iter().flatten().cloned());
        // Property 1, and 2: another edit does not touch the item's.
        if let Some(e) = edits[1..].iter().find(|e| {
            let (es, et) = (read.offset(e.range.start), read.offset(e.range.end));
            !es.zip(et).is_some_and(|(es, et)| et <= s || es >= t)
        }) {
            fail(
                format!("an additional edit {e:?} meets the main one"),
                text,
                offset,
            );
            continue;
        }
        let after = match apply(&read, text, &edits) {
            Ok(after) => after,
            Err(m) => {
                fail(m, text, offset);
                continue;
            }
        };
        n.accepted += 1;
        let data = item
            .data
            .as_ref()
            .and_then(|d| d.get("iri"))
            .and_then(|i| i.as_str());
        // Property 3: no error that the text with the best placeholder in
        // the item's place does not have, up to the end of the item's
        // text, and but for an item whose operands follow it, or for one
        // that only adds to the word it replaces, up to the word after it
        // too. A keyword may leave its operands to be typed, before what
        // follows. An item that only
        // adds to the word it replaces keeps the text as readable as it
        // was.
        let extends = s < t && main.new_text.starts_with(&text[s..t]);
        // An item whose operands follow it: a keyword, a SPARQL function,
        // a declaration's prefix name. Every other item reaches the word
        // after it (Neon review: a namespace or an attribute did not).
        let label_of = declared && main.new_text.ends_with(':');
        let keyword = label_of
            || item.kind == Some(CompletionItemKind::KEYWORD)
            || item.kind == Some(CompletionItemKind::FUNCTION);
        let reach = !keyword || extends;
        let until = |text: &str, end: usize| if reach { window(text, end) } else { end };
        let neutral = neutral
            .entry((s, t, extends, reach, attribute))
            .or_insert_with(|| {
                let replaced = extends.then_some(&text[s..t]);
                let none = attribute.then_some("");
                let typed = placeholders(lang).iter().copied();
                let typed = typed.chain(replaced).chain(none).map(|p| {
                    let mut typed = text.to_string();
                    typed.replace_range(s..t, p);
                    let read = Read::new(lang, uri, &typed);
                    read.errors(until(&typed, s + p.len()), s, usize::MAX)
                });
                typed.collect()
            });
        let accepted = Read::new(lang, uri, &after);
        let shift: isize = edits[1..]
            .iter()
            .filter_map(|e| {
                let (es, et) = (read.offset(e.range.start)?, read.offset(e.range.end)?);
                (et <= s).then(|| e.new_text.len() as isize - (et - es) as isize)
            })
            .sum();
        let start = (s as isize + shift) as usize;
        // A keyword's errors count only within it: one that reaches past
        // it is about its operands, still to be typed (or, at the end of a
        // cut text, missing, which the reader reports on the keyword up to
        // the end). Its fusing with what follows is property 4's.
        let end = start + main.new_text.len();
        let last = text[t..].trim().is_empty();
        let within = match (!keyword, last, extends) {
            (true, _, _) | (false, false, true) => usize::MAX,
            (false, true, _) => end - 1,
            (false, false, false) => end,
        };
        let now = accepted.errors(until(&after, end), start, within);
        let new = |was: &Vec<String>| {
            let mut was = was.clone();
            let new = now
                .iter()
                .filter(|m| match was.iter().position(|w| w == *m) {
                    Some(i) => {
                        was.swap_remove(i);
                        false
                    }
                    None => true,
                });
            new.cloned().collect::<Vec<_>>()
        };
        // The placeholders the syntax allows there best: those with the
        // fewest errors.
        let fewest = neutral.iter().map(Vec::len).min().unwrap_or(0);
        let allowed = neutral.iter().filter(|p| p.len() == fewest);
        // Named allowance (S2-9, PR 11 ticket 10, open): a function that is
        // no aggregate in place of the projection's `COUNT` leaves `?o`
        // unbound under `GROUP BY ?s`, which the parser reports as a syntax
        // error on the function's name.
        let s2_9 = lang == Lang::Sparql
            && &text[s..t] == "COUNT"
            && item.detail.as_deref() == Some("function");
        if let Some(least) = allowed.map(new).min_by_key(Vec::len)
            && !least.is_empty()
            && !s2_9
        {
            let base = neutral.iter().find(|p| p.len() == fewest);
            fail(
                format!("new errors {least:?}, placeholder {base:?}"),
                &after,
                start,
            );
        }
        // Property 4, where the edit's start moved with the additional
        // edits before it.
        if prefix {
            n.prefixes += 1;
        } else if let Some(iri) = data {
            match accepted.reads(start, iri) {
                Some(true) => n.terms_read += 1,
                Some(false) => fail(format!("does not read back as {iri}"), &after, start),
                // `rdf:Description` names no type: it is read as no term.
                None if cut || iri == DESCRIPTION => n.terms_unread += 1,
                None => fail(format!("reads no term, not {iri}"), &after, start),
            }
        } else if keyword && !label_of {
            if lexes(lang, &after, start, &main.new_text) {
                n.keywords_lexed += 1;
            } else {
                let m = format!("does not lex as {:?}", main.new_text);
                fail(m, &after, start);
            }
        }
    }
}

/// Whether `text` at `at` holds the words of `keyword`, each one token.
fn lexes(lang: Lang, text: &str, at: usize, keyword: &str) -> bool {
    let mut at = at;
    for word in keyword.split_whitespace() {
        let rest = &text[at..];
        let skipped = rest.len() - rest.trim_start().len();
        at += skipped;
        let end = match lang {
            Lang::Sparql => sparql_tokens(&text[at..]).first().and_then(|t| {
                (t.span.start == 0
                    && !matches!(t.kind, TokenKind::Error | TokenKind::PName | TokenKind::Var))
                .then_some(t.span.end as usize)
            }),
            Lang::Rdf(Syntax::Turtle | Syntax::TriG | Syntax::NTriples | Syntax::NQuads) => {
                tokenize(&text[at..]).first().and_then(|t| {
                    (t.start == 0 && !matches!(t.kind, Kind::Error | Kind::PName))
                        .then_some(t.end as usize)
                })
            }
            // A name: what follows it is no name character.
            Lang::Rdf(_) => text[at..]
                .starts_with(word)
                .then_some(word.len())
                .filter(|&l| {
                    !text[at + l..].starts_with(|c: char| c.is_alphanumeric() || "_-.:".contains(c))
                }),
        };
        match end {
            Some(l) if text[at..at + l].eq_ignore_ascii_case(word) => at += l,
            _ => return false,
        }
    }
    true
}

/// Whether a prefix of `text` cut at `i` ends at a token boundary: the
/// characters on its two sides are of two kinds (white space, a name
/// character, any other).
fn boundary(text: &str, i: usize) -> bool {
    let kind = |c: char| {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || "_-:".contains(c) {
            1
        } else {
            2
        }
    };
    if !text.is_char_boundary(i) {
        return false;
    }
    match (text[..i].chars().next_back(), text[i..].chars().next()) {
        (Some(a), Some(b)) => kind(a) != kind(b) || kind(a) == 2,
        _ => true,
    }
}

fn knowledge() -> Knowledge {
    let mut k = Knowledge::default();
    let uri = "file:///w/vocab.ttl";
    let a = Analysis::with_syntax(uri.into(), VOCAB, Arc::default(), true, Syntax::Turtle);
    k.set(uri, Source::Disk, Arc::new(a));
    k
}

/// The oracle over `text`, read as `lang` at `uri`.
fn oracle(lang: Lang, uri: &str, text: &str) {
    let started = Instant::now();
    assert_eq!(
        Read::new(lang, uri, text).errors(usize::MAX, usize::MAX, usize::MAX),
        Vec::<String>::new(),
        "{lang:?} is not valid"
    );
    let k = knowledge();
    let mut n = Counts::default();
    for offset in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
        check_at(lang, uri, text, offset, &k, &mut n, false);
    }
    for cut in (0..text.len()).filter(|&i| boundary(text, i)) {
        check_at(lang, uri, &text[..cut], cut, &k, &mut n, true);
    }
    let failures = std::mem::take(&mut n.failures);
    eprintln!("{lang:?}: {n:?} in {:?}", started.elapsed());
    assert!(
        failures.is_empty(),
        "{lang:?}: {} failures, the first ones:\n{}",
        failures.len(),
        failures[..failures.len().min(400)].join("\n")
    );
    match lang {
        // N-Triples and N-Quads offer nothing: a term is written whole.
        Lang::Rdf(Syntax::NTriples | Syntax::NQuads) => assert_eq!(n.offered, 0),
        _ => assert!(n.accepted > 0 && n.terms_read > 0, "{lang:?}: {n:?}"),
    }
}

#[test]
fn turtle() {
    oracle(Lang::Rdf(Syntax::Turtle), "file:///w/doc.ttl", TURTLE);
}

#[test]
fn trig() {
    oracle(Lang::Rdf(Syntax::TriG), "file:///w/doc.trig", TRIG);
}

#[test]
fn n_triples() {
    oracle(Lang::Rdf(Syntax::NTriples), "file:///w/doc.nt", NTRIPLES);
}

#[test]
fn n_quads() {
    oracle(Lang::Rdf(Syntax::NQuads), "file:///w/doc.nq", NQUADS);
}

#[test]
fn rdf_xml() {
    oracle(Lang::Rdf(Syntax::RdfXml), "file:///w/doc.rdf", RDFXML);
}

#[test]
fn owl_xml() {
    oracle(Lang::Rdf(Syntax::OwlXml), "file:///w/doc.owx", OWLXML);
}

#[test]
fn owl_functional() {
    oracle(
        Lang::Rdf(Syntax::OwlFunctional),
        "file:///w/doc.ofn",
        FUNCTIONAL,
    );
}

#[test]
fn sparql_query() {
    oracle(Lang::Sparql, "file:///w/doc.rq", QUERY);
}

#[test]
fn sparql_update() {
    oracle(Lang::Sparql, "file:///w/doc.ru", UPDATE);
}
