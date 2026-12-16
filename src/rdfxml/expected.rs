//! What may come at an offset of an RDF/XML text, for completion: a node
//! element's name, a property element's name, the value of `rdf:about`,
//! `rdf:resource` or `rdf:datatype`, or nothing; and where a new `xmlns:p`
//! declaration goes.
//!
//! The elements open at the offset ([`xml::cursor`]) are walked from the
//! root with the striping of RDF/XML 1.1 (section 2.2), as [`super::grammar`]
//! reads it: the children of `rdf:RDF` are node elements (a root that is
//! not `rdf:RDF` is one itself); a node element's children are property
//! elements; a property element holds one node element, or, with
//! `rdf:parseType="Resource"`, property elements (of a blank node), with
//! `"Collection"` node elements, with `"Triple"` one node element, and with
//! `"Literal"` (or a value the grammar reads as it) XML that is no RDF/XML.
//! A property element that has its object already (a node element closed in
//! it, non-white text, `rdf:resource`, `rdf:nodeID`, `rdf:datatype`, or a
//! property attribute) takes no element. A root named in no namespace is no
//! RDF/XML: nothing comes in it.
//!
//! An element name is not offered where replacing it would break the
//! document: in the start tag of an element whose end tag names it too.
//! The end tags a new element would meet up to the one that closes it, as
//! the scanner closes elements, are [`Expected::taken`]: completion offers
//! none of their names. This reads the text after the offset, to the end
//! tag that closes the element being named; at a DOCTYPE or other `<!`
//! markup (no comment, no CDATA section) on the way, which the scanner
//! reads past quoted text that may hold tags, nothing is offered. A value is offered only while
//! what it replaces may be an IRI: it holds no white space (a value not
//! closed runs over the line end). One closed by another quote, a later
//! attribute's or one in the element's text, holds that attribute's name or
//! the tag's `>`: it is replaced only to where the IRI typed ends, as one
//! not closed.

pub(crate) use super::grammar::names_element;
use super::xml::cursor::{At, Document, Element};
use super::xml::{self, Tag};
use crate::syntax::{RDF, Span, has_scheme};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// What may come at an offset, and what completion needs around it.
pub(crate) struct Expected<'d> {
    pub(crate) slot: Slot<'d>,
    /// The element name or attribute value typed there, whole: what an
    /// offer replaces.
    pub(crate) span: Span,
    /// The namespaces in scope, by prefix (`""` for the default namespace).
    pub(crate) prefixes: BTreeMap<&'d str, Cow<'d, str>>,
    /// The names of the end tags that a new element named at the offset
    /// would meet before the one that closes it, and that one ([`end_tags`]):
    /// a new element of one of these names would take that end tag.
    pub(crate) taken: Vec<&'d str>,
    /// Whether `rdf:Description` may be offered in node-element position:
    /// false when replacing a self-closing typed node inside
    /// `rdf:parseType="Triple"` (removing its `rdf:type` triple leaves zero).
    pub(crate) allow_description: bool,
    /// The `xml:base` values in scope at the offset, outermost first: a
    /// relative reference there resolves against the last, each resolved
    /// against the one before it, the first against the document's URL.
    pub(crate) bases: Vec<String>,
    /// The root element's start tag, where a declaration goes: `None` when
    /// it is broken (not closed by `>`, its last value not closed) or read
    /// from an entity, where none can.
    root: Option<Tag<'d>>,
}

/// What may come at an offset.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Slot<'d> {
    /// The name of a node element: `rdf:Description` or a class.
    NodeElement,
    /// The name of a property element of `Node`.
    PropertyElement(Node),
    /// The name of the innermost open element after `</`.
    EndTag { name: &'d str, closed: bool },
    /// Valid syntax attributes for the start tag being typed.
    Attribute(Vec<AttrKind>),
    /// An attribute value.
    Value {
        of: Value,
        /// The quote around it.
        quote: u8,
        /// The entity of the DOCTYPE whose reference the value starts with:
        /// its name and its replacement text.
        entity: Option<(&'d str, &'d str)>,
    },
}

/// An RDF/XML syntax attribute offered on a start tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttrKind {
    About,
    Id,
    NodeId,
    Type,
    Resource,
    Datatype,
    ParseType,
    XmlLang,
}

/// Which attribute value.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Value {
    /// `rdf:about` of a node element: a subject.
    About,
    /// `rdf:type` attribute of a node element: a class.
    Type,
    /// `rdf:resource` of a property element of `node`: the object of
    /// `property` (`None` when the element's name is no IRI).
    Resource {
        property: Option<String>,
        node: Node,
    },
    /// `rdf:datatype` of a property element.
    Datatype,
    /// `rdf:parseType` of a property element; `allow_triple` is false when
    /// the tag is self-closing or already carries another valid `parseType`
    /// on an empty closed element (switching to `Triple` with no child would
    /// report zero triples); `allow_collection` is false when the tag has
    /// `rdf:annotation` or `rdf:annotationNodeID`, which the grammar refuses
    /// with `Collection` (RDF 1.2, 6.2.20). The other attributes it refuses
    /// with a `parseType` it refuses with any.
    ParseType {
        allow_triple: bool,
        allow_collection: bool,
    },
}

/// A node element: the subject of the property elements in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Node {
    /// Its `rdf:about`, when it is an absolute IRI.
    pub(crate) about: Option<String>,
    /// The classes it names: its element name (but `rdf:Description`) and
    /// its `rdf:type` attribute. None for the blank node of
    /// `rdf:parseType="Resource"`.
    pub(crate) types: Vec<String>,
}

/// What the children of an open element are.
enum Content {
    /// Node elements.
    Nodes,
    /// Node element of an `rdf:parseType="Triple"` property element, which
    /// holds exactly one triple.
    TripleNode,
    /// Property elements of a node.
    Properties(Node),
    /// No RDF/XML element: an XML literal, or a property element that has
    /// its object.
    None,
}

const ITS: &str = "http://www.w3.org/2005/11/its";

/// What may come at byte `offset` of `doc`, which read `text`; `None` where
/// nothing does.
pub(crate) fn at<'d>(text: &'d str, doc: &'d Document<'_>, offset: usize) -> Option<Expected<'d>> {
    let c = doc.at(offset);
    if let At::EndName { span, closed } = c.at {
        let root_name = &c.open.first()?.tag.name;
        if !root_name.is(RDF, "RDF") && root_name.ns().is_none() {
            return None;
        }
        let last = c.open.last()?;
        if last.tag.name.entity || !xml::is_name(last.tag.name.raw) {
            return None;
        }
        // Do not overwrite an end tag that already closes an outer open element,
        // or close `last` early when a matching closing tag already follows.
        let outer: Vec<&str> = c.open[..c.open.len() - 1]
            .iter()
            .map(|e| e.tag.name.raw)
            .collect();
        if span.start < span.end {
            let existing = text.get(span.start as usize..span.end as usize)?;
            if outer.contains(&existing) {
                return None;
            }
        }
        if super::xml::cursor::is_already_closed(text, span.end as usize, &outer, last.tag.name.raw)
        {
            return None;
        }
        return Some(Expected {
            slot: Slot::EndTag {
                name: last.tag.name.raw,
                closed,
            },
            span,
            prefixes: c.prefixes,
            taken: Vec::new(),
            allow_description: true,
            bases: Vec::new(),
            root: None,
        });
    }
    let (content, in_triple) = match content(&c.open) {
        Some(content) => content,
        None if c.open.is_empty() => match &c.at {
            // A standalone document may start with a node element instead of
            // `rdf:RDF` (RDF/XML 1.1, 7.2.1): its start tag is in node position.
            At::Value(v) if v.tag.name.ns().is_some() && !v.tag.name.is(RDF, "RDF") => {
                (Content::Nodes, false)
            }
            At::AttrName(a) if a.tag.name.ns().is_some() && !a.tag.name.is(RDF, "RDF") => {
                (Content::Nodes, false)
            }
            _ => return None,
        },
        None => return None,
    };
    // The end tags a new element at the offset would meet, up to the one
    // that closes it.
    let mut taken = Vec::new();
    let mut self_root = None;
    let mut allow_description = true;
    let mut declarable = true;
    let bases = c.bases();
    let (slot, span) = match c.at {
        At::Name(span) => {
            let typed = text.get(span.start as usize..span.end as usize)?;
            let mut open: Vec<&str> = c.open.iter().map(|e| e.tag.name.raw).collect();
            open.push(typed);
            taken = end_tags(text, span.end as usize, &open)?;
            // Not in the start tag of an element whose end tag names it too.
            if taken.last() == Some(&typed) {
                return None;
            }
            // Inside `rdf:parseType="Triple"`, at any depth, every triple an
            // element makes is the Triple's, which must make exactly one. An
            // offer changes a name only, so the count stays when the name
            // offered makes a triple (a type, a predicate) exactly when the
            // name there makes one now; every name offered makes one but
            // `rdf:Description`, and a declaration would change how a name
            // reads. So a name in a complete start tag, a rename, is offered
            // only where it makes a triple now, and not as `rdf:Description`;
            // a name being typed (none yet, or its tag not closed by `>`) is
            // offered as anywhere; and no offer declares a prefix.
            if in_triple {
                declarable = false;
                let end = xml::raw_attrs(text, span.end as usize, |_| {});
                if !typed.is_empty() && end.how != xml::TagEnd::Cut {
                    let node = matches!(content, Content::Nodes | Content::TripleNode);
                    if !makes_a_triple(typed, &c.prefixes, node) {
                        return None;
                    }
                    allow_description = false;
                }
            }
            (
                match content {
                    Content::Nodes | Content::TripleNode => Slot::NodeElement,
                    Content::Properties(node) => Slot::PropertyElement(node),
                    Content::None => return None,
                },
                span,
            )
        }
        At::Value(v) => {
            // What the offer replaces: the value whole. One with no closing
            // quote, which the grammar reads to where the scanner ends it (a
            // `<`, the end of the text), up to there or to what ends the IRI
            // typed after the offset (white space, a `>`, the `/` of a `/>`:
            // `cursor::unclosed_run`). A value closed by the quote of a later
            // attribute holds its name, white space first, and one closed by
            // a quote in the element's text holds the tag's `>`: either is
            // cut as one not closed, after the offset; right after its
            // quote, before white space, nothing is offered (as in OWL/XML).
            let end = v.attr.value.span.end.max(v.span.end);
            let whole = text.get(v.span.start as usize..end as usize)?;
            let closed = v.attr.span.end > v.attr.value.span.end;
            let from = if closed && super::xml::cursor::closed_by_another_quote(whole) {
                if offset == v.span.start as usize
                    && whole.starts_with(|c: char| c.is_ascii_whitespace())
                {
                    return None;
                }
                offset as u32
            } else {
                v.span.end
            };
            let rest = text.get(from as usize..end as usize)?;
            let run = super::xml::cursor::unclosed_run(rest);
            let span = Span::new(v.span.start, from + run as u32);
            let value = text.get(span.start as usize..span.end as usize)?;
            if value.contains(|c: char| c.is_ascii_whitespace()) {
                return None;
            }
            let name = &v.attr.name;
            let of = match content {
                Content::Nodes | Content::TripleNode if name.is(RDF, "about") => Value::About,
                Content::Nodes | Content::TripleNode if name.is(RDF, "type") => Value::Type,
                Content::Properties(node) if name.is(RDF, "resource") => Value::Resource {
                    property: iri(&v.tag.name),
                    node,
                },
                Content::Properties(_) if name.is(RDF, "datatype") => Value::Datatype,
                Content::Properties(_) if name.is(RDF, "parseType") => {
                    parse_type_offer(text, &v, &c.open)?
                }
                _ => return None,
            };
            let quote = *text.as_bytes().get(v.span.start.checked_sub(1)? as usize)?;
            // The reference the value starts with, typed whole.
            let entity = v
                .attr
                .value
                .lead
                .filter(|(lead, _)| lead.start == v.span.start && lead.end as usize <= offset)
                .and_then(|(lead, _)| {
                    let name = text.get(lead.start as usize + 1..lead.end as usize - 1)?;
                    doc.entity(name).map(|ns| (name, ns))
                });
            if c.open.is_empty() && !v.attr.name.entity && v.attr.span.end > v.attr.value.span.end {
                self_root = Some(v.tag);
            }
            (Slot::Value { of, quote, entity }, span)
        }
        At::AttrName(a) => {
            // A tag being typed takes any attribute; one that is complete
            // has its content, and in a triple term its triples, already.
            let end = xml::raw_attrs(text, a.tag.name.span.end as usize, |_| {});
            let complete = end.how != xml::TagEnd::Cut;
            let body = if complete {
                body(text, &a.tag, &c.open)
            } else {
                Body::Empty
            };
            let attrs = tag_attrs(&content, &a.tag, body, in_triple && complete);
            if attrs.is_empty() {
                return None;
            }
            (Slot::Attribute(attrs), a.span)
        }
        At::EndName { .. } | At::Text(_) | At::Elsewhere => return None,
    };
    let root = c
        .open
        .into_iter()
        .next()
        .map(|e| e.tag)
        .or(self_root)
        .filter(|_| declarable)
        .filter(|root| {
            let closed = text
                .get(root.span.start as usize..root.span.end as usize)
                .is_some_and(|t| t.ends_with('>'))
                && root
                    .attrs
                    .last()
                    .is_none_or(|a| !a.name.entity && a.span.end > a.value.span.end);
            closed && !root.name.entity
        });
    Some(Expected {
        slot,
        span,
        prefixes: c.prefixes,
        taken,
        allow_description,
        bases,
        root,
    })
}

/// What the children of the innermost of `open` are, and whether it is
/// inside an `rdf:parseType="Triple"` property element; `None` when nothing
/// is open, or the root is no RDF/XML.
fn content(open: &[Element<'_>]) -> Option<(Content, bool)> {
    let (root, inner) = open.split_first()?;
    let name = &root.tag.name;
    let mut content = if name.is(RDF, "RDF") {
        Content::Nodes
    } else if name.ns().is_some() {
        Content::Properties(node(&root.tag))
    } else {
        return None;
    };
    let mut in_triple = false;
    for e in inner {
        content = match content {
            Content::Nodes | Content::TripleNode => Content::Properties(node(&e.tag)),
            Content::Properties(_) => property_content(e),
            Content::None => Content::None,
        };
        in_triple |= matches!(content, Content::TripleNode);
    }
    Some((content, in_triple))
}

/// What a property element holds, by its `rdf:parseType`.
fn property_content(e: &Element<'_>) -> Content {
    let parse_type = e
        .tag
        .attrs
        .iter()
        .find(|a| a.name.is(RDF, "parseType"))
        .map(|a| &*a.value.text);
    match parse_type {
        None => {
            let has_object =
                !e.children.is_empty() || e.has_text || e.tag.attrs.iter().any(fixes_object);
            if has_object {
                Content::None
            } else {
                Content::Nodes
            }
        }
        Some("Resource") => Content::Properties(Node::default()),
        Some("Collection") => Content::Nodes,
        Some("Triple") => Content::TripleNode,
        // "Literal", and any other value, which reads as it.
        Some(_) => Content::None,
    }
}

/// What follows the start tag of a property element.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Body {
    /// Nothing: [`body`].
    Empty,
    /// Character data: a literal, which takes a datatype.
    Text,
    /// Markup: a node element, or what this does not read past.
    Markup,
}

/// What the body of `tag`, in the elements `open`, starts with. It has
/// none when it is empty (`/>`, as the scanner reads the tag), or when what
/// follows its start tag, after white space, comments and processing
/// instructions, is the end of the text or an end tag that closes it: its
/// own or an open element's. One that closes nothing the scanner passes
/// over, and what follows it is the body.
fn body(text: &str, tag: &Tag<'_>, open: &[Element<'_>]) -> Body {
    if tag.empty {
        return Body::Empty;
    }
    let mut after = text.get(tag.span.end as usize..).unwrap_or("");
    loop {
        after = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let (rest, close) = match after.strip_prefix("<!--") {
            Some(rest) => (rest, "-->"),
            None => match after.strip_prefix("<?") {
                Some(rest) => (rest, "?>"),
                None => break,
            },
        };
        after = rest.find(close).map_or("", |i| &rest[i + close.len()..]);
    }
    let closes = |end: &str| {
        let name = &end[..end.bytes().position(xml::ends_name).unwrap_or(end.len())];
        name == tag.name.raw || open.iter().any(|e| e.tag.name.raw == name)
    };
    if after.is_empty() || after.strip_prefix("</").is_some_and(closes) {
        Body::Empty
    } else if after.starts_with('<') && !after.starts_with("<![CDATA[") {
        Body::Markup
    } else {
        Body::Text
    }
}

/// Whether `rdf:parseType` on `v.tag`, in the elements `open`, may be
/// offered: not when the property element already has body content
/// (changing `parseType` changes how its children read and can break them).
fn parse_type_offer(
    text: &str,
    v: &super::xml::cursor::AttrValue<'_>,
    open: &[Element<'_>],
) -> Option<Value> {
    let raw_tag = text.get(v.tag.span.start as usize..v.tag.span.end as usize)?;
    let self_closing = v.tag.empty;
    let tag_closed = raw_tag.ends_with('>');
    if body(text, &v.tag, open) != Body::Empty {
        return None;
    }
    let already_valid_other = matches!(&*v.attr.value.text, "Resource" | "Collection" | "Literal");
    let allow_triple = !self_closing && !(tag_closed && already_valid_other);
    let allow_collection = !v
        .tag
        .attrs
        .iter()
        .any(|a| a.name.is(RDF, "annotation") || a.name.is(RDF, "annotationNodeID"));
    Some(Value::ParseType {
        allow_triple,
        allow_collection,
    })
}

/// The RDF/XML syntax attributes valid on `tag` in `content` that are not
/// already present or mutually exclusive with attributes on `tag`, or with
/// the `body` of a property element, which holds one object: a child node
/// takes none that gives another, text takes `rdf:datatype`. With
/// `one_triple` (a complete tag inside `rdf:parseType="Triple"`, which
/// holds exactly one triple), none that makes a triple of its own:
/// `rdf:type` on a node element, `rdf:ID` on a property element.
fn tag_attrs(content: &Content, tag: &Tag<'_>, body: Body, one_triple: bool) -> Vec<AttrKind> {
    let has_rdf = |local: &str| tag.attrs.iter().any(|a| a.name.is(RDF, local));
    let has_xml_lang = tag
        .attrs
        .iter()
        .any(|a| a.name.ns() == Some(xml::XML_NS) && a.name.local() == "lang");
    let mut out = Vec::new();
    match content {
        Content::Nodes | Content::TripleNode => {
            if !has_rdf("about") && !has_rdf("ID") && !has_rdf("nodeID") {
                out.extend([AttrKind::About, AttrKind::Id, AttrKind::NodeId]);
            }
            if !has_rdf("type") && !one_triple {
                out.push(AttrKind::Type);
            }
            if !has_xml_lang {
                out.push(AttrKind::XmlLang);
            }
        }
        Content::Properties(_) => {
            let has_object = has_rdf("resource")
                || has_rdf("nodeID")
                || has_rdf("datatype")
                || has_rdf("parseType")
                || tag.attrs.iter().any(fixes_object);
            if !has_object {
                let all = [
                    AttrKind::Resource,
                    AttrKind::Datatype,
                    AttrKind::ParseType,
                    AttrKind::NodeId,
                ];
                out.extend(all.into_iter().filter(|kind| match kind {
                    AttrKind::ParseType => true,
                    AttrKind::Datatype => body != Body::Markup,
                    _ => body == Body::Empty,
                }));
            }
            if !has_rdf("ID") && !one_triple {
                out.push(AttrKind::Id);
            }
            if !has_xml_lang {
                out.push(AttrKind::XmlLang);
            }
        }
        Content::None => {}
    }
    out
}

/// Whether [`super::grammar`] makes a triple of the raw element name
/// `typed` under `prefixes`: a node element's `rdf:type` (none for
/// `rdf:Description` or a name `rdf:` reserves), a property element's
/// predicate (`rdf:li` too; none for `rdf:Description` or a reserved name).
/// A name in no namespace, under a prefix not declared, or whose IRI is not
/// absolute makes none; so, here, does one under `xml:` or `xmlns:`.
fn makes_a_triple(typed: &str, prefixes: &BTreeMap<&str, Cow<'_, str>>, node: bool) -> bool {
    // The prefix as the scanner splits the name.
    let colon = typed.find(':').filter(|&i| i > 0 && i + 1 < typed.len());
    let (prefix, local) = colon.map_or(("", typed), |i| (&typed[..i], &typed[i + 1..]));
    if matches!(prefix, "xml" | "xmlns") {
        return false;
    }
    let Some(ns) = prefixes.get(prefix) else {
        return false;
    };
    if ns.as_ref() == RDF && (local == "Description" || !names_element(local, node)) {
        return false;
    }
    oxiri::Iri::parse(format!("{ns}{local}")).is_ok()
}

/// Whether `attr` on a property element with no `rdf:parseType` fixes its
/// object, as [`super::grammar`] reads it: `rdf:resource`, `rdf:nodeID`,
/// `rdf:datatype`, `rdf:type`, or any property attribute.
fn fixes_object(attr: &xml::Attr<'_>) -> bool {
    let n = &attr.name;
    if n.ns() == Some(xml::XML_NS)
        || n.raw.starts_with("xml")
        || n.is(ITS, "dir")
        || n.is(ITS, "version")
    {
        return false;
    }
    if n.ns() == Some(RDF) {
        return !matches!(
            n.local(),
            "ID" | "about"
                | "parseType"
                | "version"
                | "annotation"
                | "annotationNodeID"
                | "aboutEach"
                | "aboutEachPrefix"
                | "bagID"
                | "li"
                | "RDF"
        );
    }
    true
}

/// The node a node element's start tag describes.
fn node(tag: &Tag<'_>) -> Node {
    let about = tag
        .attrs
        .iter()
        .find(|a| a.name.is(RDF, "about"))
        .map(|a| a.value.text.to_string())
        .filter(|v| has_scheme(v));
    let named = iri(&tag.name).filter(|_| !tag.name.is(RDF, "Description"));
    let typed = tag
        .attrs
        .iter()
        .filter(|a| a.name.is(RDF, "type"))
        .map(|a| a.value.text.to_string())
        .filter(|v| has_scheme(v));
    Node {
        about,
        types: named.into_iter().chain(typed).collect(),
    }
}

/// The IRI a name stands for; `None` in no namespace.
fn iri(name: &xml::Name<'_>) -> Option<String> {
    name.ns().map(|ns| format!("{ns}{}", name.local()))
}

/// The names of the end tags after the start tag whose name ends at byte
/// `from` that no element opened after it takes, up to the first that
/// names one of `open` (the elements open there, outermost first, that one
/// last): the one that closes it, as the scanner closes elements. None when
/// the start tag ends with `/>`. The start tag may end with `>` (which an
/// editor may have written with the `<`), or be cut by a `<` (which also
/// ends a value) or the end of the text. Comments, CDATA sections and
/// processing instructions are passed over. `None` at any other `<!` (a
/// DOCTYPE, unknown markup) before that end tag: the scanner reads past
/// quoted text there that may hold tags, which this does not follow.
fn end_tags<'t>(text: &'t str, from: usize, open: &[&str]) -> Option<Vec<&'t str>> {
    let end = xml::raw_attrs(text, from, |_| {});
    if end.how == xml::TagEnd::Empty {
        return Some(Vec::new());
    }
    let mut i = end.pos;
    // A tag's name as the scanner reads it: to the first byte that ends a
    // name (`</a&x;>` names `a&x;`, which closes no `a`).
    let name = |s: &'t str| &s[..s.bytes().position(xml::ends_name).unwrap_or(s.len())];
    // The elements opened after it and still open, as the scanner closes
    // them: an end tag that names one further out closes those inside it,
    // one that names none is passed over. Past `xml::MAX_DEPTH` of them, as
    // in `cursor::is_already_closed`, one is counted in `skip`, not kept,
    // and the next end tag closes it.
    let mut inner: Vec<&str> = Vec::new();
    let mut skip = 0usize;
    let mut ends = Vec::new();
    while let Some(lt) = text[i..].find('<') {
        let at = i + lt;
        let rest = &text[at..];
        if let Some(end) = rest.strip_prefix("</") {
            let end = name(end);
            if skip > 0 {
                skip -= 1;
            } else {
                match inner.iter().rposition(|n| *n == end) {
                    Some(k) => inner.truncate(k),
                    None => {
                        ends.push(end);
                        if open.contains(&end) {
                            return Some(ends);
                        }
                    }
                }
            }
            i = at + 2;
        } else if let Some((open, close)) = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")]
            .into_iter()
            .find(|(open, _)| rest.starts_with(open))
        {
            let body = &rest[open.len()..];
            i = at + open.len() + body.find(close).map_or(body.len(), |e| e + close.len());
        } else if rest.starts_with("<!") {
            return None;
        } else if rest[1..].starts_with(xml::is_name_start_char) {
            let n = name(&rest[1..]);
            let end = xml::raw_attrs(text, at + 1 + n.len(), |_| {});
            if end.how != xml::TagEnd::Empty {
                if inner.len() < xml::MAX_DEPTH {
                    inner.push(n);
                } else {
                    skip += 1;
                }
            }
            i = end.pos;
        } else {
            i = at + 1;
        }
    }
    Some(ends)
}

impl Expected<'_> {
    /// Whether a declaration of `prefix` may be added to the root: its
    /// start tag can take one ([`Expected::root`]), and declares no such
    /// prefix (one that an element inside redeclares, or undeclares, is not
    /// in scope, and a second declaration on the root would be an error).
    pub(crate) fn may_declare(&self, prefix: &str) -> bool {
        !prefix.is_empty()
            && !self.prefixes.contains_key(prefix)
            && self.root.as_ref().is_some_and(|root| {
                !root
                    .attrs
                    .iter()
                    .any(|a| a.name.prefix() == Some("xmlns") && a.name.local() == prefix)
            })
    }

    /// The insertion that declares `prefix` as `ns` on the root's start
    /// tag: after its last attribute, on a line of its own indented like it
    /// when the root's attributes are one per line, else after a space.
    /// `None` where [`Expected::may_declare`] says no.
    pub(crate) fn declare(&self, text: &str, prefix: &str, ns: &str) -> Option<(u32, String)> {
        if !self.may_declare(prefix) {
            return None;
        }
        let root = self.root.as_ref()?;
        let at = root.attrs.last().map_or(root.name.span.end, |a| a.span.end);
        let attr = format!("xmlns:{prefix}=\"{}\"", super::rename::escaped(ns, b'"'));
        let attrs = &root.attrs;
        let lined = attrs.len() >= 2
            && attrs.windows(2).all(|w| {
                text.get(w[0].span.end as usize..w[1].span.start as usize)
                    .is_some_and(|gap| gap.contains('\n'))
            });
        let last = attrs.last().map(|a| a.span.start as usize);
        let indent = last.and_then(|start| {
            let line = text[..start].rfind('\n')? + 1;
            let indent = &text[line..start];
            let crlf = text[..line].ends_with("\r\n");
            Some((indent, if crlf { "\r\n" } else { "\n" }))
        });
        Some(match indent {
            Some((indent, nl)) if lined && xml::is_whitespace(indent) => {
                (at, format!("{nl}{indent}{attr}"))
            }
            _ => (at, format!(" {attr}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EX: &str = "http://example.org/";
    const OWL: &str = "http://www.w3.org/2002/07/owl#";
    const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
    const HEAD: &str = "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"\n         xmlns:rdfs=\"http://www.w3.org/2000/01/rdf-schema#\"\n         xmlns:owl=\"http://www.w3.org/2002/07/owl#\"\n         xmlns:ex=\"http://example.org/\">\n";

    /// The slot at the `|` of `marked`, and the text it replaces.
    fn slot(marked: &str) -> Option<(String, String)> {
        let offset = marked.find('|').expect("a `|` marks the offset");
        let text = marked.replacen('|', "", 1);
        let doc = Document::read(&text);
        let e = at(&text, &doc, offset)?;
        let typed = text[e.span.start as usize..e.span.end as usize].to_string();
        Some((format!("{:?}", e.slot), typed))
    }

    fn node(about: Option<&str>, types: &[&str]) -> Node {
        Node {
            about: about.map(str::to_string),
            types: types.iter().map(|t| t.to_string()).collect(),
        }
    }

    fn element(marked: &str) -> Option<String> {
        slot(marked).map(|s| s.0)
    }

    #[test]
    fn the_children_of_rdf_rdf_are_node_elements() {
        for marked in [
            format!("{HEAD}  <|"),
            format!("{HEAD}  <owl:Cl|"),
            format!("{HEAD}  <owl:Cl|\n</rdf:RDF>\n"),
            format!("{HEAD}  <owl:Cl|/>\n</rdf:RDF>\n"),
            format!("{HEAD}  <owl:Class rdf:about=\"{EX}A\"/>\n  <|\n</rdf:RDF>\n"),
        ] {
            assert_eq!(slot(&marked).unwrap().0, "NodeElement", "{marked}");
        }
        let (_, typed) = slot(&format!("{HEAD}  <owl:Cl|ass/>\n</rdf:RDF>\n")).unwrap();
        assert_eq!(typed, "owl:Class");
    }

    #[test]
    fn a_node_elements_children_are_its_properties() {
        let got = element(&format!(
            "{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <rdfs:la|"
        ));
        let want = Slot::PropertyElement(node(Some(&format!("{EX}A")), &[&format!("{OWL}Class")]));
        assert_eq!(got.unwrap(), format!("{want:?}"));
        // rdf:Description names no class; rdf:type as an attribute does.
        let got = element(&format!(
            "{HEAD}  <rdf:Description rdf:about=\"{EX}a\" rdf:type=\"{EX}T\">\n    <|"
        ));
        let want = Slot::PropertyElement(node(Some(&format!("{EX}a")), &[&format!("{EX}T")]));
        assert_eq!(got.unwrap(), format!("{want:?}"));
        // A relative rdf:about is not resolved.
        let got = element(&format!("{HEAD}  <ex:T rdf:about=\"#a\">\n    <|"));
        let want = Slot::PropertyElement(node(None, &[&format!("{EX}T")]));
        assert_eq!(got.unwrap(), format!("{want:?}"));
    }

    /// The striping at any depth, with each `rdf:parseType`.
    #[test]
    fn the_striping_is_followed_at_any_depth() {
        let open = format!(
            "{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <rdfs:subClassOf>\n      <owl:Restriction>\n        <owl:onProperty>\n"
        );
        assert_eq!(element(&format!("{open}<|")).unwrap(), "NodeElement");
        let deeper = format!("{open}<owl:ObjectProperty rdf:about=\"{EX}p\">\n<|");
        let want = Slot::PropertyElement(node(
            Some(&format!("{EX}p")),
            &[&format!("{OWL}ObjectProperty")],
        ));
        assert_eq!(element(&deeper).unwrap(), format!("{want:?}"));
        let resource = format!(
            "{open}<owl:ObjectProperty rdf:about=\"{EX}p\">\n<ex:q rdf:parseType=\"Resource\">\n<|"
        );
        assert_eq!(
            element(&resource).unwrap(),
            format!("{:?}", Slot::PropertyElement(Node::default()))
        );
        for collection in ["Collection", "Triple"] {
            let marked = format!(
                "{open}<owl:Thing rdf:about=\"{EX}x\">\n<ex:q rdf:parseType=\"{collection}\">\n<ex:A rdf:about=\"{EX}b\"/>\n<|"
            );
            assert_eq!(element(&marked).unwrap(), "NodeElement", "{collection}");
        }
        // A root that is a node element.
        let rooted = format!("<ex:A xmlns:ex=\"{EX}\" xmlns:rdf=\"{RDF}\">\n  <|");
        let want = Slot::PropertyElement(node(None, &[&format!("{EX}A")]));
        assert_eq!(element(&rooted).unwrap(), format!("{want:?}"));
    }

    #[test]
    fn nothing_in_an_xml_literal_or_after_the_object() {
        let open = format!("{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    ");
        for marked in [
            format!("{open}<rdfs:comment rdf:parseType=\"Literal\"><|"),
            format!("{open}<rdfs:comment rdf:parseType=\"Literal\"><b><owl:Cl|"),
            format!("{open}<rdfs:comment rdf:parseType=\"Literal\"><b>\n<ex:q rdf:resource=\"|"),
            format!("{open}<rdfs:comment rdf:parseType=\"Other\"><|"),
            format!("{open}<rdfs:subClassOf rdf:resource=\"{EX}B\"><|"),
            format!("{open}<rdfs:subClassOf><owl:Class/><|"),
            format!("{open}<rdfs:label rdf:datatype=\"{EX}d\"><|"),
        ] {
            assert_eq!(slot(&marked), None, "{marked}");
        }
    }

    #[test]
    fn nothing_in_text_comments_attribute_names_or_a_root_in_no_namespace() {
        for marked in [
            format!("{HEAD}  <owl:Class>\n    <rdfs:label>a|</rdfs:label>"),
            format!("{HEAD}  <!-- <owl:Cl| -->"),
            format!("{HEAD}  <owl:Class rdf:ab|out=\"x\"/>"),
            "<?xml version=\"1.0\"?>\n<rdf:R|".to_string(),
            format!("{HEAD}  <owl:Class rdf:nodeID=\"|"),
            format!("{HEAD}  <owl:Class>\n    <rdfs:label xml:lang=\"|"),
            // rdf:about on a property element, rdf:resource on a node element.
            format!("{HEAD}  <owl:Class>\n    <rdfs:label rdf:about=\"|"),
            format!("{HEAD}  <owl:Class rdf:resource=\"|"),
            // Turtle read as RDF/XML.
            "<http://example.org/a> <h|ttp://example.org/p> <http://example.org/b> .\n".to_string(),
        ] {
            assert_eq!(slot(&marked), None, "{marked}");
        }
    }

    /// Renaming the start tag of an element with an end tag would leave
    /// the end tag naming the old one.
    #[test]
    fn no_name_in_the_start_tag_of_an_element_with_an_end_tag() {
        for marked in [
            format!("{HEAD}  <owl:Cl|ass rdf:about=\"{EX}A\">\n  </owl:Class>\n</rdf:RDF>\n"),
            format!("{HEAD}  <owl:Class| rdf:about=\"a>b\">\n  </owl:Class>\n"),
            format!("{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <rdfs:la|bel>x</rdfs:label>\n"),
            // Cut by a `<`, in a value too, and closed further on.
            format!(
                "{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <|rdfs:label xml:lang=\"en>A</rdfs:label>\n"
            ),
            format!(
                "{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <rdfs:label|\n    </rdfs:label>\n"
            ),
        ] {
            assert_eq!(slot(&marked), None, "{marked}");
        }
        for marked in [
            format!("{HEAD}  <owl:Cl|ass rdf:about=\"{EX}A\"/>\n</rdf:RDF>\n"),
            format!("{HEAD}  <owl:Cl| rdf:about=\"a/>b\"\n</rdf:RDF>\n"),
            // Closed by the `>` an editor writes with the `<`.
            format!("{HEAD}  <|>\n</rdf:RDF>\n"),
            format!("{HEAD}  <owl:Cl|>\n</rdf:RDF>\n"),
            // Another end tag that starts with the name.
            format!(
                "{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <rdfs:la|\n    <rdfs:label>x</rdfs:label>\n"
            ),
        ] {
            assert!(slot(&marked).is_some(), "{marked}");
        }
    }

    /// The end tags a new element would meet: those that name no element
    /// open are passed over by the scanner, and one of their names would
    /// take them too.
    #[test]
    fn the_end_tags_a_new_element_meets() {
        let taken = |marked: &str| {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let doc = Document::read(&text);
            let e = at(&text, &doc, offset).unwrap();
            e.taken.iter().map(|t| t.to_string()).collect::<Vec<_>>()
        };
        let open = format!("{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    <rdfs:subClassOf>\n");
        assert_eq!(
            taken(&format!(
                "{open}      <owl:Cl|\n      <owl:Thing><rdfs:label>x</rdfs:label></owl:Thing>\n    </rdfs:subClassOf>\n  </owl:Class>\n"
            )),
            ["rdfs:subClassOf"]
        );
        assert_eq!(
            taken(&format!(
                "{open}      <owl:Cl|>\n    </rdfs:label>\n  </owl:Class>\n"
            )),
            ["rdfs:label", "owl:Class"]
        );
        assert_eq!(
            taken(&format!("{open}      <owl:Cl|/>\n    </rdfs:subClassOf>\n")),
            Vec::<String>::new()
        );
    }

    #[test]
    fn values_of_about_resource_and_datatype() {
        let open = format!("{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    ");
        let (got, typed) =
            slot(&format!("{HEAD}  <owl:Class rdf:about=\"{EX}Wid|get\"/>")).unwrap();
        let want = Slot::Value {
            of: Value::About,
            quote: b'"',
            entity: None,
        };
        assert_eq!((got, typed), (format!("{want:?}"), format!("{EX}Widget")));
        let (got, typed) = slot(&format!("{open}<rdfs:subClassOf rdf:resource='{EX}B|")).unwrap();
        let want = Slot::Value {
            of: Value::Resource {
                property: Some(format!("{RDFS}subClassOf")),
                node: node(Some(&format!("{EX}A")), &[&format!("{OWL}Class")]),
            },
            quote: b'\'',
            entity: None,
        };
        assert_eq!((got, typed), (format!("{want:?}"), format!("{EX}B")));
        let (got, _) = slot(&format!("{open}<ex:n rdf:datatype=\"|\">1</ex:n>")).unwrap();
        let want = Slot::Value {
            of: Value::Datatype,
            quote: b'"',
            entity: None,
        };
        assert_eq!(got, format!("{want:?}"));
    }

    /// A value not closed runs over the line end: past it, nothing.
    #[test]
    fn a_value_not_closed_ends_at_the_line() {
        let open = format!("{HEAD}  <owl:Class rdf:about=\"{EX}A\">\n    ");
        let (_, typed) = slot(&format!(
            "{open}<rdfs:subClassOf rdf:resource=\"{EX}B|\n    <rdfs:label>x</rdfs:label>"
        ))
        .unwrap();
        assert_eq!(typed, format!("{EX}B"));
        assert_eq!(
            slot(&format!(
                "{open}<rdfs:subClassOf rdf:resource=\"{EX}B\n  |  <rdfs:label>x</rdfs:label>"
            )),
            None
        );
        // Closed by the quote of the next attribute: it would delete its name.
        assert_eq!(
            slot(&format!(
                "{open}<ex:n rdf:datatype=\"| xml:lang=\"en\">1</ex:n>"
            )),
            None
        );
    }

    #[test]
    fn a_value_that_starts_with_an_entity() {
        let marked = format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE rdf:RDF [\n  <!ENTITY xsd \"http://www.w3.org/2001/XMLSchema#\">\n]>\n{}  <owl:DatatypeProperty rdf:about=\"{EX}p\">\n    <rdfs:range rdf:resource=\"&xsd;str|\"/>",
            HEAD.split_once('\n').unwrap().1
        );
        let (got, typed) = slot(&marked).unwrap();
        assert!(
            got.contains("entity: Some((\"xsd\", \"http://www.w3.org/2001/XMLSchema#\"))"),
            "{got}"
        );
        assert_eq!(typed, "&xsd;str");
        // Inside the reference: not typed whole yet.
        let (got, _) = slot(&marked.replace("&xsd;str|", "&xs|d;str")).unwrap();
        assert!(got.contains("entity: None"), "{got}");
    }

    #[test]
    fn a_declaration_goes_after_the_roots_last_attribute() {
        let check = |head: &str, want: &str| {
            let marked = format!("{head}  <|\n</rdf:RDF>\n");
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let doc = Document::read(&text);
            let e = at(&text, &doc, offset).unwrap();
            assert!(e.may_declare("skos"));
            let (at, new) = e
                .declare(&text, "skos", "http://www.w3.org/2004/02/skos/core#")
                .unwrap();
            let after = format!("{}{new}{}", &text[..at as usize], &text[at as usize..]);
            assert!(after.starts_with(want), "{after}");
        };
        let skos = "xmlns:skos=\"http://www.w3.org/2004/02/skos/core#\"";
        // One per line: a line of its own, indented like them.
        check(
            HEAD,
            &HEAD.replace(
                "example.org/\">",
                &format!("example.org/\"\n         {skos}>"),
            ),
        );
        let crlf = HEAD.replace('\n', "\r\n");
        check(
            &crlf,
            &crlf.replace(
                "example.org/\">",
                &format!("example.org/\"\r\n         {skos}>"),
            ),
        );
        // On one line, or alone: after a space.
        let one = format!("<rdf:RDF xmlns:rdf=\"{RDF}\" xmlns:ex=\"{EX}\">\n");
        check(&one, &one.replace("\">", &format!("\" {skos}>")));
        let alone = format!("<rdf:RDF\n    xmlns:rdf=\"{RDF}\">\n");
        check(&alone, &alone.replace("\">", &format!("\" {skos}>")));
    }

    /// A root tag broken off takes no declaration: it would land in its
    /// value, or past its end.
    #[test]
    fn a_broken_root_takes_no_declaration() {
        for head in [
            format!("<rdf:RDF xmlns:rdf=\"{RDF}\" xmlns:ex=\"http://www.w3.org/1999/02/22\n"),
            format!("<rdf:RDF xmlns:rdf=\"{RDF}\"\n"),
        ] {
            let text = format!("{head}  <rdf:Description>\n    <");
            let doc = Document::read(&text);
            let e = at(&text, &doc, text.len()).unwrap();
            assert!(!e.may_declare("skos"), "{text}");
            assert_eq!(e.declare(&text, "skos", "http://example.org/s#"), None);
        }
    }

    #[test]
    fn a_prefix_the_root_declares_is_not_declared_again() {
        let text = format!(
            "<rdf:RDF xmlns:rdf=\"{RDF}\" xmlns:ex=\"{EX}\">\n  <rdf:Description xmlns:ex=\"\">\n    <\n"
        );
        let doc = Document::read(&text);
        let e = at(&text, &doc, text.len() - 1).unwrap();
        // Undeclared inside, declared on the root.
        assert!(!e.prefixes.contains_key("ex"));
        assert!(!e.may_declare("ex"));
        assert!(!e.may_declare("rdf"));
        assert!(e.may_declare("skos"));
        assert!(!e.may_declare(""));
    }

    #[test]
    fn a_root_node_element_takes_rdf_about_values() {
        let want = format!(
            "{:?}",
            Slot::Value {
                of: Value::About,
                quote: b'"',
                entity: None,
            }
        );
        for (marked, expected_typed) in [
            (
                format!(
                    "<?xml version=\"1.0\"?>\n<owl:Class xmlns:rdf=\"{RDF}\" xmlns:owl=\"{OWL}\" rdf:about=\"{EX}Pe|\"/>\n"
                ),
                format!("{EX}Pe"),
            ),
            (
                format!("<rdf:Description xmlns:rdf=\"{RDF}\" rdf:about=\"{EX}A|B\"/>\n"),
                format!("{EX}AB"),
            ),
            (
                format!("<owl:Class xmlns:rdf=\"{RDF}\" xmlns:owl=\"{OWL}\" rdf:about=\"{EX}Pe|"),
                format!("{EX}Pe"),
            ),
        ] {
            let (got, typed) = slot(&marked).expect(&marked);
            assert_eq!((got, typed), (want.clone(), expected_typed), "{marked}");
        }
        // Declarations on a closed root node element never overlap the value edit.
        let marked =
            format!("<owl:Class xmlns:rdf=\"{RDF}\" xmlns:owl=\"{OWL}\" rdf:about=\"{EX}Pe|\"/>\n");
        let offset = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let doc = Document::read(&text);
        let e = at(&text, &doc, offset).unwrap();
        assert!(e.may_declare("skos"));
        let (ins, _) = e
            .declare(&text, "skos", "http://www.w3.org/2004/02/skos/core#")
            .unwrap();
        assert!(ins < e.span.start || ins > e.span.end);
        // Unclosed value ending in `>` cannot take a declaration.
        let unclosed =
            format!("<owl:Class xmlns:rdf=\"{RDF}\" xmlns:owl=\"{OWL}\" rdf:about=\"{EX}Pe>|");
        let offset = unclosed.find('|').unwrap();
        let text = unclosed.replacen('|', "", 1);
        let doc = Document::read(&text);
        let e = at(&text, &doc, offset).unwrap();
        assert!(!e.may_declare("skos"));
        // Root `rdf:RDF`, a root in no namespace, or `rdf:resource` on a root node: nothing.
        for marked in [
            format!("<rdf:RDF xmlns:rdf=\"{RDF}\" rdf:about=\"{EX}A|\"/>"),
            format!("<Class xmlns:rdf=\"{RDF}\" rdf:about=\"{EX}A|\"/>"),
            format!("<owl:Class xmlns:rdf=\"{RDF}\" xmlns:owl=\"{OWL}\" rdf:resource=\"{EX}A|\"/>"),
        ] {
            assert_eq!(slot(&marked), None, "{marked}");
        }
    }

    #[test]
    fn a_property_with_text_or_property_attributes_takes_no_node_element() {
        let open = format!("{HEAD}  <rdf:Description rdf:about=\"{EX}s\">\n    ");
        for marked in [
            format!("{open}<ex:q>text<|</ex:q>"),
            format!("{open}<ex:q><![CDATA[text]]><|</ex:q>"),
            format!("{open}<ex:q ex:label=\"abc\"><|</ex:q>"),
            format!("{open}<ex:q rdf:type=\"{EX}T\"><|</ex:q>"),
            format!("{open}<ex:q rdf:value=\"x\"><|</ex:q>"),
        ] {
            assert_eq!(slot(&marked), None, "{marked}");
        }
        // Whitespace-only content, comments, and syntax attributes that do not
        // fix the object still allow a node element.
        for marked in [
            format!("{open}<ex:q>  \n  <|</ex:q>"),
            format!("{open}<ex:q><!-- note --><|</ex:q>"),
            format!("{open}<ex:q rdf:ID=\"r1\"><|</ex:q>"),
            format!("{open}<ex:q xml:lang=\"en\"><|</ex:q>"),
            format!("{open}<ex:q rdf:annotation=\"{EX}a\"><|</ex:q>"),
        ] {
            assert_eq!(element(&marked).as_deref(), Some("NodeElement"), "{marked}");
        }
    }

    /// The attributes offered at the `|` of `marked`.
    fn attrs(marked: &str) -> Vec<AttrKind> {
        let offset = marked.find('|').expect("a `|` marks the offset");
        let text = marked.replacen('|', "", 1);
        let doc = Document::read(&text);
        match at(&text, &doc, offset).map(|e| e.slot) {
            Some(Slot::Attribute(attrs)) => attrs,
            other => panic!("{marked}: {other:?}"),
        }
    }

    /// Neon re-check: an empty element has no body to read, so what
    /// follows it is not scanned (an unclosed comment runs to the end).
    #[test]
    fn timing_an_empty_element_s_body_is_not_scanned() {
        let open = format!("{HEAD}  <rdf:Description rdf:about=\"{EX}s\">\n    <ex:p |/>");
        let rest = "x".repeat(4 << 20);
        let cost = |after: &str| {
            let marked = format!("{open}{after}{rest}");
            let offset = marked.find('|').expect("a cursor");
            let text = marked.replacen('|', "", 1);
            let doc = Document::read(&text);
            (0..5)
                .map(|_| {
                    let t = std::time::Instant::now();
                    for _ in 0..20 {
                        std::hint::black_box(at(&text, &doc, offset));
                    }
                    t.elapsed()
                })
                .min()
                .expect("five rounds")
        };
        let (closed, open_comment) = (cost("<!-- c -->"), cost("<!-- c "));
        assert!(
            open_comment < closed * 3,
            "closed {closed:?}, unclosed {open_comment:?}"
        );
    }

    /// Audit A1/A2/A2-07: a property element holds one object. Where its
    /// content gives one, no attribute that gives another is offered: none
    /// beside a child node, `rdf:datatype` alone beside text.
    #[test]
    fn a_property_with_a_child_or_text_takes_no_object_attribute() {
        use AttrKind::*;
        let open = format!("{HEAD}  <rdf:Description rdf:about=\"{EX}s\">\n    ");
        let close = "\n  </rdf:Description>\n</rdf:RDF>\n";
        for body in [
            "<ex:C/>",
            "\n      <ex:C rdf:about=\"x\"/>\n    ",
            "<rdf:Description/>",
            // Neon review: a comment or a PI is no content.
            "<!-- note --> <ex:C/>",
            "<?pi x?><ex:C/>",
        ] {
            assert_eq!(
                attrs(&format!("{open}<ex:p |>{body}</ex:p>{close}")),
                [ParseType, Id, XmlLang],
                "{body}"
            );
        }
        for body in [
            "text",
            "\n  Alice ",
            "<![CDATA[text]]>",
            "&amp;",
            "<!-- note -->text",
        ] {
            assert_eq!(
                attrs(&format!("{open}<ex:p |>{body}</ex:p>{close}")),
                [Datatype, ParseType, Id, XmlLang],
                "{body}"
            );
        }
        // No content, or a tag still being typed: any of them.
        for marked in [
            format!("{open}<ex:p |></ex:p>{close}"),
            format!("{open}<ex:p |>\n    </ex:p>{close}"),
            format!("{open}<ex:p |><!-- note --></ex:p>{close}"),
            format!("{open}<ex:p |> <?pi x?> <!-- a --><!-- b -->\n</ex:p>{close}"),
            format!("{open}<ex:p |/>{close}"),
            format!("{open}<ex:p |>{close}"),
            format!("{open}<ex:p |"),
            format!("{open}<ex:p |\n    <ex:q>text</ex:q>{close}"),
            // CI chaos (seed 1592590361, iteration 26153): a `<` that
            // starts no tag after it is not its content yet either.
            format!("{open}<ex:p |\n    <{close}"),
        ] {
            assert_eq!(
                attrs(&marked),
                [Resource, Datatype, ParseType, NodeId, Id, XmlLang],
                "{marked}"
            );
        }
    }

    #[test]
    fn end_tags_matches_scanner_on_unquoted_attrs_and_quoted_gt() {
        // Quoted `>` in a nested self-closing tag (A1): outer tag is still matched.
        assert_eq!(
            slot(&format!(
                "{HEAD}  <|ex:Person><ex:Person ex:q=\">\"/></ex:Person>\n</rdf:RDF>\n"
            )),
            None
        );
        // Unquoted attribute word runs over `/>` in xml.rs, leaving the tag open
        // to match the following `</rdf:Description>` (chaos 2065).
        assert_eq!(
            slot(&format!(
                "{HEAD}  <|rdf:Description rdf:about=rce=\"{EX}b\"/></rdf:Description>\n</rdf:RDF>\n"
            )),
            None
        );
        // Non-name-char attribute name (`!`) with quoted `>` still reads as self-closing.
        assert_eq!(
            slot(&format!(
                "{HEAD}  <|ex:Person><ex:Person !=\"x>\"/></ex:Person>\n</rdf:RDF>\n"
            )),
            None
        );
    }

    /// Past [`xml::MAX_DEPTH`] open elements, as in
    /// `cursor::is_already_closed`, a start tag is counted, not kept, and
    /// an end tag closes one so counted: each end tag searches at most
    /// that many names.
    #[test]
    fn end_tags_keeps_at_most_max_depth_open_elements() {
        let n = xml::MAX_DEPTH + 50;
        let text = format!("<a>{}{}", "<x>".repeat(n), "</y>".repeat(n));
        let ends = end_tags(&text, 2, &["a"]).unwrap();
        assert_eq!(ends.len(), xml::MAX_DEPTH);
        assert!(ends.iter().all(|e| *e == "y"), "{ends:?}");
        // Under the cap, as before: an end tag closes the one it names.
        let text = "<a><x><x></x></x></y></a>";
        assert_eq!(end_tags(text, 2, &["a"]).unwrap(), ["y", "a"]);
    }

    /// 100,000 unmatched start tags, then 100,000 unmatched end tags, after
    /// the `<` typed: the end tags it meets in linear time.
    #[test]
    fn timing_end_tags_after_many_unmatched_tags() {
        let n = 100_000;
        let text = format!("<a>{}{}", "<x>".repeat(n), "</y>".repeat(n));
        let t = std::time::Instant::now();
        let ends = end_tags(&text, 2, &["a"]).unwrap();
        let took = t.elapsed();
        assert_eq!(ends.len(), xml::MAX_DEPTH);
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
    }

    #[test]
    fn existing_rdf_description_in_parse_type_triple_is_not_retyped() {
        let open = format!(
            "{HEAD}  <rdf:Description rdf:about=\"{EX}s\">\n    <ex:says rdf:parseType=\"Triple\">\n      "
        );
        assert_eq!(
            slot(&format!(
                "{open}<|rdf:Description rdf:about=\"{EX}a\"><ex:p rdf:resource=\"{EX}b\"/></rdf:Descrip"
            )),
            None
        );
        // Typing a fresh or partial name still offers node elements.
        assert_eq!(
            element(&format!("{open}<rdf:Des|")).as_deref(),
            Some("NodeElement")
        );
        // Replacing a self-closing typed node in `parseType="Triple"` forbids `rdf:Description`.
        let marked = format!("{open}<|ex:Person rdf:about=\"{EX}a\"/></ex:says>");
        let offset = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let doc = Document::read(&text);
        let e = at(&text, &doc, offset).unwrap();
        assert!(!e.allow_description);
        // A tag the scanner does not close is a name being typed, also when
        // its text ends in the `>` of a value with no closing quote.
        let marked = format!("{open}<|ex:Person rdf:about=\"{EX}a>");
        let offset = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let doc = Document::read(&text);
        let e = at(&text, &doc, offset).unwrap();
        assert!(e.allow_description);
    }

    /// Audit A1/A2/A2-09: inside `rdf:parseType="Triple"` an attribute
    /// that makes a triple of its own (`rdf:type` on a node element,
    /// `rdf:ID` on a property element, which reifies) is not offered in a
    /// complete start tag: the term would hold two.
    #[test]
    fn an_attribute_never_adds_a_second_triple_to_a_triple_term() {
        use AttrKind::*;
        let open = format!(
            "{HEAD}  <rdf:Description rdf:about=\"{EX}s\">\n    <ex:says rdf:parseType=\"Triple\">\n      "
        );
        let close = "\n    </ex:says>\n  </rdf:Description>\n</rdf:RDF>\n";
        // The audit's trigger.
        assert_eq!(
            attrs(&format!("{open}<rdf:Description ex:q=\"A\" |/>{close}")),
            [About, Id, NodeId, XmlLang]
        );
        assert_eq!(
            attrs(&format!(
                "{open}<rdf:Description rdf:about=\"{EX}a\"><ex:p |>b</ex:p></rdf:Description>{close}"
            )),
            [Datatype, ParseType, XmlLang]
        );
        // Deeper in the term, too.
        assert_eq!(
            attrs(&format!(
                "{open}<rdf:Description rdf:about=\"{EX}a\"><ex:p><ex:C |/></ex:p></rdf:Description>{close}"
            )),
            [About, Id, NodeId, XmlLang]
        );
        // A tag being typed is offered what any is.
        assert_eq!(
            attrs(&format!("{open}<rdf:Description |")),
            [About, Id, NodeId, Type, XmlLang]
        );
        // Outside a triple term both are offered.
        let open = format!("{HEAD}  ");
        assert_eq!(
            attrs(&format!(
                "{open}<rdf:Description ex:q=\"A\" |/>\n</rdf:RDF>\n"
            )),
            [About, Id, NodeId, Type, XmlLang]
        );
        assert_eq!(
            attrs(&format!(
                "{open}<rdf:Description rdf:about=\"{EX}a\"><ex:p |>b</ex:p></rdf:Description>\n</rdf:RDF>\n"
            )),
            [Datatype, ParseType, Id, XmlLang]
        );
    }
}
