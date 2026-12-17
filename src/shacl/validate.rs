//! SHACL Core validation over a [`Graph`] that is both the data graph and
//! the shapes graph.
//!
//! The shape model ([`super::model`]) says which nodes are shapes, with
//! their paths, targets and parameters; its shapes are compiled into
//! constraints once (lazily, as targets and shape parameters reach them),
//! then every shape with a target validates its focus nodes. Covered: all targets (including implicit class targets and
//! the `rdfs:subClassOf` closure), all property paths, and every SHACL Core
//! constraint component; `sh:deactivated`, `sh:severity` and `sh:message`.
//! SHACL-SPARQL: SPARQL-based constraints (`sh:sparql`), SPARQL-based
//! constraint components (`sh:ConstraintComponent` with SELECT or ASK
//! validators) and SPARQL-based targets (`sh:target` with `sh:select`), run
//! through [`super::sparql`]. A query that cannot run is a [`Failure`].
//!
//! A check has one of three [`Verdict`]s: it conforms, it violates, or it
//! is unknown, when something it needs could not be checked (a [`Failure`]
//! says what). `sh:not`, `sh:node`, `sh:and`, `sh:or`, `sh:xone` and the
//! qualified counts read an unknown answer three ways and report nothing
//! it leaves open; a known answer is kept, an unknown one only for the root
//! focus node being validated.
//!
//! Choices where the spec leaves room:
//! - a recursive shape reference (the same shape on the same focus node
//!   while it is being checked) conforms. An answer that rested on one is
//!   provisional: when the check it took to conform does not, the answer is
//!   dropped, and where that check's results are the root focus node's, the
//!   root focus node is checked again, so the results do not depend on the
//!   order of the shapes. A nesting deeper than 64
//!   shapes is cut short and reported as a [`Failure`], and is unknown;
//! - a shape whose `sh:path` is ill-formed (including one nested deeper than
//!   64 levels, one that contains itself, and one too large: see
//!   [`model::path`]) checks nothing and is unknown, with a [`Failure`] that
//!   is an error;
//! - a validation has a [`Budget`]: past its result cap it stops with
//!   [`Report::capped`] set, past its steps (of path evaluation and of the
//!   constraints [`meter`] names) with a [`Failure`]. Each root focus node
//!   has its own allowance of shape checks: one that uses it up stops its
//!   root shape, with a [`Failure`], and the next root shape is validated;
//! - an implicit class target is also taken from `owl:Class` (common in
//!   ontologies that type their shapes' classes with OWL);
//! - `sh:pattern` uses the `regex` crate (linear time); XPath's `x` flag
//!   drops whitespace outside character classes, `q` quotes the pattern, and
//!   a pattern it does not take (`\i`, or too large) is a [`Failure`]: its
//!   shape is unknown where nothing else violates it;
//! - literal comparisons follow [`super::literal`].

use super::literal;
use super::model::{self, Path, Shapes};
use super::sparql::{self, Answer, Cancel, Fail, Role};
use super::vocab::{self, Param};
use crate::rdf::Index;
use crate::rdf::graph::{Graph, Id, Term};
use crate::syntax::Iri;
use meter::{Sink, Values};
use regex::{Regex, RegexBuilder};
use rustc_hash::{FxHashMap, FxHashSet};
use scope::{Added, Reaches};
use spareval::QuerySolution;
use spargebra::Query;
use spargebra::term::{NamedNode, Term as RdfTerm, Variable};
use std::cmp::Ordering;
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// One `sh:ValidationResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationResult {
    pub focus: Id,
    /// The property shape's path (`sh:resultPath`); for `sh:closed`, the
    /// predicate that is not allowed.
    pub path: Option<Path>,
    pub value: Option<Id>,
    /// A SPARQL solution's `?value` that is not a term of the graph (a
    /// count, a string the query built); `value` is then None.
    pub(crate) computed_value: Option<RdfTerm>,
    /// `sh:sourceShape`.
    pub shape: Id,
    /// `sh:sourceConstraintComponent`.
    pub component: Iri,
    /// `sh:resultSeverity`: the shape's `sh:severity`, else `sh:Violation`.
    pub severity: Iri,
    /// The `sh:message` values (`fn messages`): the shape's, else for SPARQL
    /// the constraint's or the validator's, else the component's.
    pub messages: Vec<Id>,
    /// Messages computed for this result: a SPARQL solution's `?message`, or
    /// `messages` with their `{?var}` / `{$var}` templates filled, as (text,
    /// language tag). When not empty, these replace `messages`.
    pub computed_messages: Vec<(String, Option<Iri>)>,
    /// `sh:sourceConstraint`: the SPARQL constraint that produced the result.
    pub constraint: Option<Id>,
    /// The graph triple that states the constraint's parameter.
    pub(crate) param: u32,
}

/// A query in the shapes that could not run: it does not parse, breaks the
/// SHACL-SPARQL restrictions, fails to evaluate, or a solution bound
/// `?failure` to true. The SHACL specification calls the whole validation a
/// failure then; the other results are still reported.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    /// The node whose `sh:select` / `sh:ask` failed, or the shape that was
    /// cut short or skipped.
    pub(crate) node: Id,
    /// The graph triple that states the query (or the `sh:path`).
    pub(crate) triple: Option<u32>,
    pub message: String,
    pub(crate) kind: FailureKind,
}

/// What a [`Failure`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureKind {
    /// A query that could not run to the end.
    Query,
    /// A shape cut short: nested too deep, or past the step budget.
    Cut,
    /// A shape that checks nothing for its `sh:path`, which is not a
    /// well-formed path.
    Path,
    /// A constraint that cannot be checked: a parameter whose value cannot
    /// be read (not a count, not a list), an `sh:pattern` the regex engine
    /// does not take.
    Constraint,
}

/// What a validation found.
#[derive(Debug, Default)]
pub struct Report {
    pub results: Vec<ValidationResult>,
    pub failures: Vec<Failure>,
    /// Validation stopped at [`Budget::results`]: there are more results.
    pub(crate) capped: bool,
    /// For a focus node with results that the dataset's nodes reached
    /// (see [`validate_dataset`]) without mentioning it: the dataset's node
    /// it was reached from. Empty for [`validate_report`].
    pub(crate) reached_from: FxHashMap<Id, Id>,
}

fn sh(local: &str) -> Iri {
    Iri::intern(&format!("{}{local}", super::SH))
}

/// The `sh:...ConstraintComponent` IRI of a component.
fn component(name: &str) -> Iri {
    sh(&format!("{name}ConstraintComponent"))
}

type ShapeIx = u32;

/// What a check of a focus node against a shape found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Conforms,
    Violates,
    /// Something it needs could not be checked: a [`Failure`] says what.
    Unknown,
}

#[derive(Clone, Copy)]
enum Bound {
    MinExclusive,
    MinInclusive,
    MaxExclusive,
    MaxInclusive,
}

enum C {
    Class(Id),
    Datatype(Iri),
    /// Bits: 1 IRI, 2 blank node, 4 literal.
    NodeKind(u8),
    MinCount(u64),
    MaxCount(u64),
    Range(Bound, Id),
    MinLength(u64),
    MaxLength(u64),
    Pattern(Regex),
    LanguageIn(Vec<String>),
    UniqueLang,
    Equals(Iri),
    Disjoint(Iri),
    LessThan(Iri, bool),
    Not(ShapeIx),
    And(Vec<ShapeIx>),
    Or(Vec<ShapeIx>),
    Xone(Vec<ShapeIx>),
    Node(ShapeIx),
    Property(ShapeIx),
    Qualified {
        shape: ShapeIx,
        /// The qualified value shapes of the parents' property shapes,
        /// `shape` among them.
        siblings: Rc<[ShapeIx]>,
        count: u64,
        max: bool,
    },
    Closed(FxHashSet<Iri>),
    HasValue(Id),
    In(FxHashSet<Id>),
    Sparql(Rc<Check>),
}

/// A SPARQL-based constraint, or a shape's use of a SPARQL-based constraint
/// component, ready to run.
struct Check {
    query: Query,
    ask: bool,
    /// `sh:sourceConstraint` (SPARQL constraints only).
    constraint: Option<Id>,
    component: Iri,
    /// `sh:message` templates.
    messages: Vec<Id>,
    /// Component parameters, pre-bound by name.
    bindings: Vec<(Variable, Id)>,
    /// The node holding the query.
    source: Id,
    /// May run once for many focus nodes ([`sparql::batchable`]).
    batch: bool,
}

/// A SPARQL-based constraint component.
struct Component {
    iri: Iri,
    /// (`sh:path`, variable name, `sh:optional`).
    params: Vec<(Iri, String, bool)>,
    node_validator: Option<Id>,
    property_validator: Option<Id>,
    validator: Option<Id>,
    /// Its `sh:message` values.
    messages: Vec<Id>,
}

/// The messages of a result (decision 10-A, SHACL 2.1.5): the shape's,
/// else those of `node` (the SPARQL constraint or the validator), else
/// `fallback` (the component's).
fn messages(g: &Graph, shape: &Shape, node: Id, fallback: &[Id]) -> Vec<Id> {
    if !shape.messages.is_empty() {
        return shape.messages.clone();
    }
    let own: Vec<Id> = g.objects(node, vocab::get().message).collect();
    if own.is_empty() {
        fallback.to_vec()
    } else {
        own
    }
}

/// The local name of `iri`: after its last `#`, `/` or `:`.
fn local_name(iri: &str) -> &str {
    iri.rsplit(['#', '/', ':']).next().unwrap_or(iri)
}

/// The prefixes `sh:prefixes` of `node` declares (`sh:declare`), following
/// `owl:imports`.
fn prefixes(g: &Graph, node: Id) -> Vec<(String, String)> {
    let v = vocab::get();
    let mut out = Vec::new();
    let mut seen = FxHashSet::default();
    let mut todo: Vec<Id> = g.objects(node, v.prefixes).collect();
    while let Some(x) = todo.pop() {
        if !seen.insert(x) {
            continue;
        }
        for d in g.objects(x, v.declare) {
            let text = |p: Iri| {
                g.object(d, p).and_then(|o| match g.term(o) {
                    Term::Iri(i) => Some(i.as_str()),
                    t => t.literal().map(|l| l.0),
                })
            };
            if let (Some(p), Some(ns)) = (text(v.prefix), text(v.namespace)) {
                out.push((p.to_string(), ns.to_string()));
            }
        }
        todo.extend(g.objects(x, v.owl_imports));
    }
    out
}

/// The `sh:select` (or, with `ask`, `sh:ask`) of `node`: (whether ASK, text,
/// triple).
fn query_text<'a>(g: &Graph<'a>, node: Id, ask: bool) -> Option<(bool, &'a str, u32)> {
    let v = vocab::get();
    g.out(node)
        .filter(|t| !g.is_repeat(t.0))
        .find_map(|(i, t)| {
            let is_ask = t.p == v.ask;
            if t.p != v.select && !(ask && is_ask) {
                return None;
            }
            g.term(t.o).literal().map(|l| (is_ask, l.0, i))
        })
}

/// The query of `node` prepared (and whether it is ASK), or why it cannot
/// run; `None` when `node` has no query.
fn prepare(
    g: &Graph,
    node: Id,
    ask: bool,
    path: Option<&Path>,
    role: &Role,
) -> Option<Result<(Query, bool), Failure>> {
    let (is_ask, text, triple) = query_text(g, node, ask)?;
    Some(
        sparql::prepare(text, &prefixes(g, node), path, role)
            .map(|q| (q, is_ask))
            .map_err(|message| Failure {
                node,
                triple: Some(triple),
                message,
                kind: FailureKind::Query,
            }),
    )
}

/// The SPARQL-based constraint components declared in `g`: instances of
/// `sh:ConstraintComponent` (or a subclass) with an IRI and parameters.
/// Those of SHACL Core, which `shacl.ttl` declares and DASH gives
/// validators, are left out: the validator implements them.
fn components(g: &Graph) -> Vec<Component> {
    let v = vocab::get();
    let mut nodes: Vec<Id> = model::subclasses(g, v.constraint_component)
        .into_iter()
        .flat_map(|c| g.subjects(v.rdf_type, c))
        .collect();
    dedup(&mut nodes);
    nodes
        .into_iter()
        .filter_map(|n| {
            let iri = g.as_iri(n).filter(|i| !i.starts_with(super::SH))?;
            let params: Vec<(Iri, String, bool)> = g
                .objects(n, v.parameter)
                .filter_map(|p| {
                    let path = g.as_iri(g.object(p, v.path)?)?;
                    let optional = g.objects(p, v.optional).any(|o| {
                        matches!(g.term(o).literal(), Some(("true", dt, _)) if dt == v.xsd_boolean)
                    });
                    Some((path, local_name(path.as_str()).to_string(), optional))
                })
                .collect();
            (!params.is_empty()).then(|| Component {
                iri,
                params,
                node_validator: g.object(n, v.node_validator),
                property_validator: g.object(n, v.property_validator),
                validator: g.object(n, v.validator),
                messages: g.objects(n, v.message).collect(),
            })
        })
        .collect()
}

impl C {
    fn component(&self) -> Iri {
        component(match self {
            C::Class(_) => "Class",
            C::Datatype(_) => "Datatype",
            C::NodeKind(_) => "NodeKind",
            C::MinCount(_) => "MinCount",
            C::MaxCount(_) => "MaxCount",
            C::Range(Bound::MinExclusive, _) => "MinExclusive",
            C::Range(Bound::MinInclusive, _) => "MinInclusive",
            C::Range(Bound::MaxExclusive, _) => "MaxExclusive",
            C::Range(Bound::MaxInclusive, _) => "MaxInclusive",
            C::MinLength(_) => "MinLength",
            C::MaxLength(_) => "MaxLength",
            C::Pattern(_) => "Pattern",
            C::LanguageIn(_) => "LanguageIn",
            C::UniqueLang => "UniqueLang",
            C::Equals(_) => "Equals",
            C::Disjoint(_) => "Disjoint",
            C::LessThan(_, false) => "LessThan",
            C::LessThan(_, true) => "LessThanOrEquals",
            C::Not(_) => "Not",
            C::And(_) => "And",
            C::Or(_) => "Or",
            C::Xone(_) => "Xone",
            C::Node(_) => "Node",
            C::Property(_) => "Property",
            C::Qualified { max: false, .. } => "QualifiedMinCount",
            C::Qualified { max: true, .. } => "QualifiedMaxCount",
            C::Closed(_) => "Closed",
            C::HasValue(_) => "HasValue",
            C::In(_) => "In",
            C::Sparql(c) => return c.component,
        })
    }
}

struct Shape {
    node: Id,
    /// `Some` for a property shape.
    path: Option<Path>,
    /// `sh:deactivated`: every node conforms.
    deactivated: bool,
    /// A constraint of it was left out, with a [`Failure`]: its `sh:path`
    /// is ill-formed (then nothing is checked), a pattern does not compile,
    /// or a query does not prepare. A check it does not violate is unknown.
    incomplete: bool,
    severity: Iri,
    messages: Vec<Id>,
    constraints: Vec<(C, u32)>,
}

impl Shape {
    /// A node shape with nothing to check.
    fn empty(node: Id) -> Shape {
        Shape {
            node,
            path: None,
            deactivated: false,
            incomplete: false,
            severity: vocab::get().violation,
            messages: Vec::new(),
            constraints: Vec::new(),
        }
    }

    /// A constraint left out for `why`: the shape is incomplete.
    fn left_out(&mut self, why: Failure, failures: &mut Vec<Failure>) {
        self.incomplete = true;
        failures.push(why);
    }
}

const MAX_DEPTH: usize = 64;

/// Shapes with fewer focus nodes run SPARQL checks one by one: a batched run
/// may evaluate the query over the whole graph before matching the focus
/// nodes, which pays off only for many.
const MIN_BATCH: usize = 16;

/// Nor do shapes with fewer than one focus node per this many triples: a
/// query the optimizer would start from `$this` can, batched, start from a
/// pattern over the whole graph (20 focus nodes in 300,000
/// triples ran 50x slower batched).
const TRIPLES_PER_BATCHED_FOCUS: usize = 1000;

/// Too few focus nodes for the graph's size to run SPARQL checks batched.
fn sparse(focus: usize, triples: usize) -> bool {
    focus.saturating_mul(TRIPLES_PER_BATCHED_FOCUS) < triples
}

/// The property path rooted at `node`: the shape model's ([`model::path`]),
/// with nested repetitions merged ([`merged`]).
#[cfg(test)]
pub(crate) fn parse_path(g: &Graph, node: Id) -> Path {
    merged(model::path(g, node))
}

/// `p` with every repetition directly inside another merged into one (see
/// [`repeated`]), from the innermost out.
fn merged(p: Path) -> Path {
    let each = |ps: Vec<Path>| -> Vec<Path> { ps.into_iter().map(merged).collect() };
    match p {
        Path::Inverse(q) => Path::Inverse(Box::new(merged(*q))),
        Path::Sequence(ps) => Path::Sequence(each(ps)),
        Path::Alternative(ps) => Path::Alternative(each(ps)),
        Path::ZeroOrMore(q) => repeated(Repeat::Star, merged(*q)),
        Path::OneOrMore(q) => repeated(Repeat::Plus, merged(*q)),
        Path::ZeroOrOne(q) => repeated(Repeat::Optional, merged(*q)),
        p @ (Path::Predicate(_) | Path::Invalid) => p,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Repeat {
    Star,
    Plus,
    Optional,
}

/// `inner` repeated, with a repetition directly inside another merged into
/// one: `(p*)*`, `(p+)*`, `(p?)*`, `(p*)+`, `(p?)+`, `(p+)?` and `(p*)?` are
/// all `p*`, and doubled `+` or `?` is the same `+` or `?`. Nested closures
/// would otherwise cost the size of the graph to the power of the nesting.
fn repeated(outer: Repeat, inner: Path) -> Path {
    let merge = |inner: Repeat| if inner == outer { inner } else { Repeat::Star };
    match inner {
        Path::ZeroOrMore(q) => wrap(Repeat::Star, *q),
        Path::OneOrMore(q) => wrap(merge(Repeat::Plus), *q),
        Path::ZeroOrOne(q) => wrap(merge(Repeat::Optional), *q),
        other => wrap(outer, other),
    }
}

fn wrap(kind: Repeat, p: Path) -> Path {
    let p = Box::new(p);
    match kind {
        Repeat::Star => Path::ZeroOrMore(p),
        Repeat::Plus => Path::OneOrMore(p),
        Repeat::Optional => Path::ZeroOrOne(p),
    }
}

fn well_formed(p: &Path) -> bool {
    match p {
        Path::Predicate(_) => true,
        Path::Invalid => false,
        Path::Sequence(ps) | Path::Alternative(ps) => ps.iter().all(well_formed),
        Path::Inverse(q) | Path::ZeroOrMore(q) | Path::OneOrMore(q) | Path::ZeroOrOne(q) => {
            well_formed(q)
        }
    }
}

/// `pattern` with the XPath regular expression flags (`sh:flags`), or why
/// the regex engine does not take it.
fn regex(pattern: &str, flags: &str) -> Result<Regex, String> {
    let pat = if flags.contains('q') {
        regex::escape(pattern)
    } else {
        xsd_pattern(pattern, flags.contains('x'))
    };
    RegexBuilder::new(&pat)
        .case_insensitive(flags.contains('i'))
        .dot_matches_new_line(flags.contains('s'))
        .multi_line(flags.contains('m'))
        .size_limit(1 << 22)
        .build()
        .map_err(|e| match e {
            regex::Error::CompiledTooBig(_) => "it is too large".to_string(),
            // The last line names what it does not take.
            e => e
                .to_string()
                .lines()
                .last()
                .unwrap_or_default()
                .trim()
                .trim_start_matches("error: ")
                .to_string(),
        })
}

/// An XSD regular expression in the `regex` crate's syntax. In a character
/// class, an XSD subtraction `-[` is the crate's `--[`, and `&`, `~` and a
/// `-` beside another `-` are characters, not the crate's set operators.
/// With `x`, the whitespace outside classes goes.
fn xsd_pattern(pattern: &str, x: bool) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut class = 0u32;
    let mut escaped = false;
    let mut prev = None;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        match c {
            // An escaped character is no `-` of a `--`: `[\--9]` is a range.
            _ if escaped => {
                escaped = false;
                out.push(c);
                prev = None;
                continue;
            }
            '\\' => escaped = true,
            '[' => class += 1,
            ']' => class = class.saturating_sub(1),
            ' ' | '\t' | '\n' | '\r' if x && class == 0 => continue,
            '-' if class > 0 && next == Some('[') => out.push('-'),
            '-' if class > 0 && (next == Some('-') || prev == Some('-')) => out.push('\\'),
            '&' | '~' if class > 0 => out.push('\\'),
            _ => {}
        }
        out.push(c);
        prev = Some(c);
    }
    out
}

/// The count `id` states: an integer in the lexical form of `xsd:integer`
/// (`-0` is 0) that is not negative. One past `u64::MAX` is that: more than
/// any number of values.
fn number(g: &Graph, id: Id) -> Result<u64, String> {
    let lex = g.term(id).literal().map_or("", |l| l.0);
    let digits = lex.strip_prefix('+').unwrap_or(lex);
    match literal::integer(lex) {
        Some(n) if n >= 0 => Ok(u64::try_from(n).unwrap_or(u64::MAX)),
        None if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => Ok(u64::MAX),
        _ => Err("its value must be an integer that is not negative".into()),
    }
}

/// Compiles the shapes of a [`Shapes`] model into constraints, lazily: a
/// shape is compiled once a root or a compiled shape refers to it.
struct Compiler<'g, 'a> {
    g: &'g Graph<'a>,
    model: &'g Shapes,
    shapes: Vec<Shape>,
    index: FxHashMap<Id, ShapeIx>,
    /// Shapes reserved but not built yet. Building one only reserves the
    /// shapes it refers to, so a chain of thousands of `sh:node` references
    /// compiles without recursion (and without overflowing the stack).
    pending: Vec<(Id, ShapeIx)>,
    components: Vec<Component>,
    failures: Vec<Failure>,
    /// The qualified value shapes of each parent's property shapes.
    qualified: FxHashMap<Id, Rc<[ShapeIx]>>,
}

impl Compiler<'_, '_> {
    fn shape(&mut self, node: Id) -> ShapeIx {
        if let Some(&i) = self.index.get(&node) {
            return i;
        }
        let ix = self.shapes.len() as ShapeIx;
        self.index.insert(node, ix);
        self.shapes.push(Shape::empty(node));
        self.pending.push((node, ix));
        ix
    }

    /// Build every reserved shape, including those found while building. A
    /// node the model has no shape for (a literal, an IRI with no triples)
    /// has nothing to check: every value conforms to it.
    fn build_pending(&mut self) {
        let model = self.model;
        while let Some((node, ix)) = self.pending.pop() {
            let built = match model.get(node) {
                Some(s) => self.build(s),
                None => Shape::empty(node),
            };
            self.shapes[ix as usize] = built;
        }
    }

    fn shapes(&mut self, nodes: Vec<Id>) -> Vec<ShapeIx> {
        nodes.into_iter().map(|n| self.shape(n)).collect()
    }

    /// The literal `true` (the spec names only that one, not `"1"^^xsd:boolean`).
    fn is_true(&self, id: Id) -> bool {
        self.boolean(id) == Ok(true)
    }

    /// Whether `id` is the literal `true`, of the `xsd:boolean` literals:
    /// `"1"` is not (the W3C case `uniqueLang-002`). A term that is no
    /// `xsd:boolean` is an error.
    fn boolean(&self, id: Id) -> Result<bool, String> {
        match self.g.term(id).literal() {
            Some((lex @ ("true" | "false" | "1" | "0"), dt, _))
                if dt == vocab::get().xsd_boolean =>
            {
                Ok(lex == "true")
            }
            _ => Err("its value must be true or false".into()),
        }
    }

    /// The failure for the parameter triple `ti` of shape `node`, whose
    /// value cannot be read as a constraint for `why`.
    fn unread(&self, node: Id, ti: u32, why: &str) -> Failure {
        let p = self.g.triple_at(ti).p;
        Failure {
            node,
            triple: Some(ti),
            message: format!(
                "sh:{} cannot be checked ({why}): no value is checked against it",
                local_name(p.as_str())
            ),
            kind: FailureKind::Constraint,
        }
    }

    /// The constraints of model shape `s`.
    fn build(&mut self, s: &model::Shape) -> Shape {
        #[cfg(test)]
        SHAPES_BUILT.with(|c| c.set(c.get() + 1));
        let g = self.g;
        let model = self.model;
        let v = vocab::get();
        let node = s.node;
        // Its parameters (every SHACL triple it is the subject of), in order.
        let own: Vec<(u32, Iri, Id)> = s
            .params
            .iter()
            .map(|&i| {
                let t = g.triple_at(i);
                (i, t.p, t.o)
            })
            .collect();
        let first = |p: Iri| own.iter().find(|t| t.1 == p).map(|t| t.2);
        let path = s.path.as_ref().map(|(p, _)| merged(p.clone()));
        let deactivated = own
            .iter()
            .any(|t| t.1 == v.deactivated && self.is_true(t.2));
        let ill_formed = path.as_ref().is_some_and(|p| !well_formed(p));
        if ill_formed && !deactivated {
            self.failures.push(Failure {
                node,
                triple: s.path.as_ref().map(|p| p.1),
                message: format!(
                    "sh:path is not a well-formed property path (empty, not a path, a list of fewer than two members or one that does not end at rdf:nil, a node with more than one path operator, too large, or nested deeper than {MAX_DEPTH} levels): this shape is not validated"
                ),
                kind: FailureKind::Path,
            });
        }
        let mut shape = Shape {
            node,
            deactivated,
            incomplete: ill_formed && !deactivated,
            path,
            severity: first(v.severity)
                .and_then(|s| g.as_iri(s))
                .unwrap_or(v.violation),
            messages: own
                .iter()
                .filter(|t| t.1 == v.message)
                .map(|t| t.2)
                .collect(),
            constraints: Vec::new(),
        };
        if deactivated || ill_formed {
            return shape;
        }
        let property_shape = shape.path.is_some();
        let flags = first(v.flags)
            .and_then(|f| g.term(f).literal())
            .map_or("", |l| l.0);
        let mut qualified_done = false;
        for &(ti, p, o) in &own {
            let Some(param) = v.param(p) else {
                if (p == v.qualified_value_shape) && property_shape && !qualified_done {
                    qualified_done = true;
                    self.qualified(node, (ti, o), &own, &mut shape);
                }
                continue;
            };
            let iri = || g.as_iri(o).ok_or("its value must be an IRI");
            let literal = || {
                let lexical = g.term(o).literal().map(|l| l.0);
                lexical.ok_or("its value must be a literal")
            };
            let shape_node = || match g.term(o) {
                Term::Value(_) => Err("its value must be a shape, not a literal"),
                _ => Ok(o),
            };
            let members = |head: Id| -> Result<Vec<Id>, &str> {
                let cells = model::well_formed_list(g, head)
                    .ok_or("its value must be an RDF list that ends at rdf:nil")?;
                Ok(cells.into_iter().map(|m| g.triple_at(m).o).collect())
            };
            let shape_members = |head: Id| -> Result<Vec<Id>, &str> {
                let shapes = members(head)?;
                match shapes.iter().any(|&m| matches!(g.term(m), Term::Value(_))) {
                    true => Err("its members must be shapes, not literals"),
                    false => Ok(shapes),
                }
            };
            // A constraint, nothing to check (`sh:closed false`, a count on
            // a node shape), or why the value cannot be read.
            let c: Result<Option<C>, String> = (|| {
                Ok(Some(match param {
                    Param::Class => iri().map(|_| C::Class(o))?,
                    Param::Datatype => C::Datatype(iri()?),
                    Param::NodeKind => C::NodeKind(match iri()?.as_str().strip_prefix(super::SH) {
                        Some("IRI") => 1,
                        Some("BlankNode") => 2,
                        Some("Literal") => 4,
                        Some("BlankNodeOrIRI") => 3,
                        Some("BlankNodeOrLiteral") => 6,
                        Some("IRIOrLiteral") => 5,
                        _ => return Err("its value is not one of the six node kinds".into()),
                    }),
                    Param::MinCount if property_shape => C::MinCount(number(g, o)?),
                    Param::MaxCount if property_shape => C::MaxCount(number(g, o)?),
                    Param::MinExclusive => literal().map(|_| C::Range(Bound::MinExclusive, o))?,
                    Param::MinInclusive => literal().map(|_| C::Range(Bound::MinInclusive, o))?,
                    Param::MaxExclusive => literal().map(|_| C::Range(Bound::MaxExclusive, o))?,
                    Param::MaxInclusive => literal().map(|_| C::Range(Bound::MaxInclusive, o))?,
                    Param::MinLength => C::MinLength(number(g, o)?),
                    Param::MaxLength => C::MaxLength(number(g, o)?),
                    Param::Pattern => C::Pattern(regex(literal()?, flags)?),
                    Param::LanguageIn => C::LanguageIn(
                        members(o)?
                            .into_iter()
                            .filter_map(|m| g.term(m).literal().map(|l| l.0.to_ascii_lowercase()))
                            .collect(),
                    ),
                    Param::UniqueLang if property_shape => match self.boolean(o)? {
                        true => C::UniqueLang,
                        false => return Ok(None),
                    },
                    Param::Equals => C::Equals(iri()?),
                    Param::Disjoint => C::Disjoint(iri()?),
                    Param::LessThan if property_shape => C::LessThan(iri()?, false),
                    Param::LessThanOrEquals if property_shape => C::LessThan(iri()?, true),
                    Param::Not => C::Not(self.shape(shape_node()?)),
                    Param::And => C::And(self.shapes(shape_members(o)?)),
                    Param::Or => C::Or(self.shapes(shape_members(o)?)),
                    Param::Xone => C::Xone(self.shapes(shape_members(o)?)),
                    Param::Node => C::Node(self.shape(shape_node()?)),
                    Param::Property => C::Property(self.shape(shape_node()?)),
                    Param::Closed => {
                        if !self.boolean(o)? {
                            return Ok(None);
                        }
                        // The property shapes' paths that are a single IRI.
                        let mut allowed: FxHashSet<Iri> = own
                            .iter()
                            .filter(|t| t.1 == v.property)
                            .filter_map(|t| model.get(t.2)?.path.as_ref())
                            .filter_map(|&(_, i)| g.as_iri(g.triple_at(i).o))
                            .collect();
                        for t in own.iter().filter(|t| t.1 == v.ignored_properties) {
                            let ignored = members(t.2).map_err(
                                |_| "sh:ignoredProperties must be an RDF list that ends at rdf:nil",
                            )?;
                            allowed.extend(ignored.into_iter().filter_map(|m| g.as_iri(m)));
                        }
                        C::Closed(allowed)
                    }
                    Param::HasValue => C::HasValue(o),
                    Param::In => C::In(members(o)?.into_iter().collect()),
                    _ => return Ok(None),
                }))
            })();
            match c {
                Ok(Some(c)) => shape.constraints.push((c, ti)),
                Ok(None) => {}
                Err(why) => shape.left_out(self.unread(node, ti, &why), &mut self.failures),
            }
        }
        for &(ti, p, o) in &own {
            if p == v.sparql {
                self.sparql_constraint(&mut shape, ti, o);
            }
        }
        self.component_uses(&mut shape);
        shape
    }

    /// The SPARQL-based constraint `c` of `shape` (stated by triple `ti`).
    fn sparql_constraint(&mut self, shape: &mut Shape, ti: u32, c: Id) {
        let g = self.g;
        let v = vocab::get();
        if g.objects(c, v.deactivated).any(|d| self.is_true(d)) {
            return;
        }
        let path = shape.path.as_ref();
        let (query, _) = match prepare(g, c, false, path, &sparql::constraint_role()) {
            None => return,
            Some(Err(f)) => return shape.left_out(f, &mut self.failures),
            Some(Ok(q)) => q,
        };
        let check = Check {
            batch: sparql::batchable(&query),
            query,
            ask: false,
            constraint: Some(c),
            component: component("SPARQL"),
            messages: messages(g, shape, c, &[]),
            bindings: Vec::new(),
            source: c,
        };
        shape.constraints.push((C::Sparql(Rc::new(check)), ti));
    }

    /// The SPARQL-based components whose mandatory parameters `shape` has,
    /// one check per value of a sole parameter. Their parameters may be any
    /// predicate, so all of the shape's triples are looked at.
    fn component_uses(&mut self, shape: &mut Shape) {
        if self.components.is_empty() {
            return;
        }
        let g = self.g;
        let own: Vec<(u32, Iri, Id)> = g
            .out(shape.node)
            .filter(|t| !g.is_repeat(t.0))
            .map(|(i, t)| (i, t.p, t.o))
            .collect();
        for comp in &self.components {
            // A check for each value of a sole parameter, each from its own
            // triple; with several, one for the first value of each.
            let mut uses: Vec<(u32, Vec<(Variable, Id)>)> = Vec::new();
            if let [(path, name, _)] = comp.params.as_slice() {
                let mut seen = FxHashSet::default();
                for &(ti, _, o) in own.iter().filter(|t| t.1 == *path) {
                    if seen.insert(o) {
                        uses.push((ti, vec![(Variable::new_unchecked(name.as_str()), o)]));
                    }
                }
            } else {
                let mut bindings = Vec::new();
                let mut first = None;
                let complete = comp.params.iter().all(|(path, name, optional)| {
                    match own.iter().find(|t| t.1 == *path) {
                        Some(&(ti, _, o)) => {
                            first.get_or_insert(ti);
                            bindings.push((Variable::new_unchecked(name.as_str()), o));
                            true
                        }
                        None => *optional,
                    }
                });
                if let Some(param) = first.filter(|_| complete) {
                    uses.push((param, bindings));
                }
            }
            if uses.is_empty() {
                continue;
            }
            let property = shape.path.is_some();
            let specific = if property {
                comp.property_validator
            } else {
                comp.node_validator
            };
            // sh:nodeValidator / sh:propertyValidator take SELECT queries,
            // sh:validator ASK queries.
            let Some((validator, ask)) = specific
                .filter(|&s| query_text(g, s, false).is_some())
                .map(|s| (s, false))
                .or_else(|| comp.validator.map(|s| (s, true)))
            else {
                continue;
            };
            let mut names: Vec<String> = ["this", "shapesGraph", "currentShape"]
                .map(String::from)
                .into();
            if ask {
                names.push("value".into());
            }
            names.extend(comp.params.iter().map(|(_, name, _)| name.clone()));
            let (query, is_ask) = match prepare(
                g,
                validator,
                ask,
                shape.path.as_ref(),
                &Role::PreBound(names),
            ) {
                None => continue,
                Some(Err(f)) => {
                    shape.left_out(f, &mut self.failures);
                    continue;
                }
                Some(Ok(q)) => q,
            };
            let messages = messages(g, shape, validator, &comp.messages);
            let batch = !is_ask && sparql::batchable(&query);
            for (param, bindings) in uses {
                let check = Check {
                    batch,
                    query: query.clone(),
                    ask: is_ask,
                    constraint: None,
                    component: comp.iri,
                    messages: messages.clone(),
                    bindings,
                    source: validator,
                };
                shape.constraints.push((C::Sparql(Rc::new(check)), param));
            }
        }
    }

    /// The qualified value shapes of the property shapes of `parent`, found
    /// once for all its children.
    fn qualified_of(&mut self, parent: Id) -> Rc<[ShapeIx]> {
        if let Some(found) = self.qualified.get(&parent) {
            return found.clone();
        }
        let (g, v) = (self.g, vocab::get());
        let mut nodes: Vec<Id> = g
            .objects(parent, v.property)
            .flat_map(|ps| g.objects(ps, v.qualified_value_shape))
            .collect();
        #[cfg(test)]
        SIBLINGS_READ.with(|c| c.set(c.get() + nodes.len()));
        dedup(&mut nodes);
        let found: Rc<[ShapeIx]> = self.shapes(nodes).into();
        self.qualified.insert(parent, found.clone());
        found
    }

    /// `sh:qualifiedValueShape` with its counts and, when asked, the sibling
    /// shapes its conforming values must not conform to.
    fn qualified(
        &mut self,
        node: Id,
        (qi, q): (u32, Id),
        own: &[(u32, Iri, Id)],
        shape: &mut Shape,
    ) {
        let g = self.g;
        let v = vocab::get();
        if let Term::Value(_) = g.term(q) {
            let why = "its value must be a shape, not a literal";
            return shape.left_out(self.unread(node, qi, why), &mut self.failures);
        }
        let mut disjoint = false;
        for &(ti, _, o) in own.iter().filter(|t| t.1 == v.qualified_disjoint) {
            match self.boolean(o) {
                Ok(yes) => disjoint |= yes,
                Err(why) => shape.left_out(self.unread(node, ti, &why), &mut self.failures),
            }
        }
        let siblings: Rc<[ShapeIx]> = if !disjoint {
            Rc::from([])
        } else {
            let parents: Vec<Id> = g.subjects(v.property, node).collect();
            match parents.as_slice() {
                &[parent] => self.qualified_of(parent),
                _ => {
                    let mut all: Vec<ShapeIx> = Vec::new();
                    for parent in parents {
                        all.extend(self.qualified_of(parent).iter());
                    }
                    #[cfg(test)]
                    SIBLINGS_READ.with(|c| c.set(c.get() + all.len()));
                    all.sort_unstable();
                    all.dedup();
                    all.into()
                }
            }
        };
        let qs = self.shape(q);
        for &(ti, p, o) in own {
            let max = if p == v.qualified_min_count {
                false
            } else if p == v.qualified_max_count {
                true
            } else {
                continue;
            };
            match number(g, o) {
                Ok(count) => shape.constraints.push((
                    C::Qualified {
                        shape: qs,
                        siblings: siblings.clone(),
                        count,
                        max,
                    },
                    ti,
                )),
                Err(why) => shape.left_out(self.unread(node, ti, &why), &mut self.failures),
            }
        }
    }
}

/// What one validation may spend before it stops: results kept, and steps:
/// those of path evaluation (closure and sequence work, which a graph can
/// make quadratic or worse) and those of constraints whose work can exceed
/// their values (see [`meter`]). Shape checks are counted per root focus
/// node, as `checks`: shape-valued constraints that keep no answer can
/// make those exponential, and a linear number of them is never cut.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Budget {
    pub(crate) results: usize,
    pub(crate) steps: u64,
    pub(crate) checks: u64,
}

impl Default for Budget {
    fn default() -> Self {
        let results = 25_000;
        #[cfg(test)]
        let results = RESULT_CAP.get().unwrap_or(results);
        Budget {
            results,
            steps: 40_000_000,
            checks: 40_000_000,
        }
    }
}

/// Ids kept in [`Run::memo`] at most; past that it starts over.
const MEMO_IDS: usize = 8 << 20;

/// The most focus nodes one SPARQL-based target may select.
const MAX_TARGETS: usize = 1_000_000;

#[cfg(test)]
thread_local! {
    /// Nodes looked at to find the instances of classes, to tell a run that
    /// walks the whole graph from one among a few nodes.
    pub(crate) static TARGETS_LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// SPARQL checks run for one focus node, and run once for a batch.
    static QUERIES_RUN: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    /// Results made, taken by a sink or not.
    static RESULTS_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The results a default [`Budget`] keeps, when set.
    pub(crate) static RESULT_CAP: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// Rows read by the walks back from a dataset's nodes.
    static ROWS_WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Nodes looked at to find the subclasses of a class.
    static CLASS_NODES_WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Checks whose answers [`Run::settle`] looked at.
    static SETTLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Sibling shapes read to make the sibling lists of qualified shapes.
    static SIBLINGS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Shape checks made, and shapes compiled.
    pub(crate) static SHAPE_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static SHAPES_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Run<'r, 'g, 'a> {
    g: &'g Graph<'a>,
    shapes: &'r [Shape],
    stack: Vec<(ShapeIx, Id)>,
    /// The checks on `stack` (a bit each, by depth) that a recursive
    /// reference was answered "conforms" for while they run.
    relied: u128,
    /// Times an answer rested on such a reference, or on a provisional one.
    assumed: u64,
    /// The [`Run::conforms`] calls running: at 0, a check's results are
    /// the root focus node's.
    asked: u32,
    /// A check whose results are the root focus node's violated after it
    /// was relied on: what was found while it was taken to conform is not
    /// all.
    again: bool,
    /// The root shape being validated: steps spent outside its checks
    /// (finding its focus nodes) count for it.
    root: ShapeIx,
    /// A class and its subclasses, by class.
    subclasses: FxHashMap<Id, Rc<FxHashSet<Id>>>,
    /// The known answers, each with whether it is provisional: it rested
    /// on a check still running, and leaves when that check does not
    /// conform. `provisional` lists those, in the order found.
    conforms: FxHashMap<(ShapeIx, Id), (bool, bool)>,
    provisional: Vec<(ShapeIx, Id)>,
    /// The pairs whose answer was unknown, for one root focus node: asked
    /// again there, they are unknown at once.
    unknown: FxHashSet<(ShapeIx, Id)>,
    /// The values along a path from a node, by path (the address of the
    /// [`Path`] in its shape), node and direction. Closures and sequences
    /// nested in other paths ask for the same ones over and over.
    memo: FxHashMap<(usize, Id, bool), Rc<[Id]>>,
    memo_ids: usize,
    /// The graph as a SPARQL dataset, when the shapes use SPARQL.
    ix: Option<&'r Index<'g>>,
    ev: &'r sparql::Engine,
    cancel: Cancel,
    /// `cancel` said so.
    stopped: bool,
    budget: Budget,
    steps: u64,
    /// Shape checks the root focus node being validated may still make.
    checks: u64,
    since_poll: u64,
    /// The step budget ran out.
    exhausted: bool,
    /// The root focus node being validated ran out of shape checks.
    cut: bool,
    /// `stopped`, `exhausted` or `cut`: read on every step, so one flag.
    halt: bool,
    /// Unknown answers met so far: each failure, depth cut and check of an
    /// incomplete shape. A check during which it moved is unknown, unless a
    /// logical constraint settled it ([`Run::settled`]).
    unknowns: u64,
    failures: Vec<Failure>,
    /// The focus nodes of the shape being validated: a SPARQL check that
    /// reaches one of them runs once for all of them, when there are at
    /// least `min_batch`.
    min_batch: usize,
    /// Only these nodes (sorted) can be focus nodes of the root shape being
    /// validated; targets are looked for among them rather than in the
    /// whole graph. See [`Focus`].
    among: Option<Rc<[Id]>>,
    batch: Vec<Id>,
    in_batch: FxHashSet<Id>,
    /// The solutions of such runs per focus node, by shape and check (`None`
    /// when the check runs per focus node).
    batched: FxHashMap<(Id, *const Check), Option<sparql::ByFocus>>,
    json: fn(&str) -> bool,
}

fn kind_bits(t: Term) -> u8 {
    match t {
        Term::Iri(_) => 1,
        Term::Blank(_) => 2,
        Term::Value(crate::syntax::Node::Literal { .. }) => 4,
        Term::Value(_) => 0,
    }
}

/// `langMatches` basic filtering: `*` matches any tag, else the range or a
/// tag that starts with it followed by `-` (ranges are lower-cased).
fn lang_matches(tag: &str, range: &str) -> bool {
    let tag = tag.to_ascii_lowercase();
    range == "*"
        || tag == range
        || (tag.len() > range.len()
            && tag.starts_with(range)
            && tag.as_bytes()[range.len()] == b'-')
}

fn dedup(v: &mut Vec<Id>) {
    if v.len() < 2 {
        return;
    }
    let mut seen = FxHashSet::default();
    v.retain(|x| seen.insert(*x));
}

impl Run<'_, '_, '_> {
    /// The values reached from `x` along `path` (backwards when `inv`).
    fn values(&mut self, path: &Path, x: Id, inv: bool) -> Rc<[Id]> {
        match path {
            Path::Predicate(p) => {
                let mut out: Vec<Id> = if inv {
                    self.g.subjects(*p, x).collect()
                } else {
                    self.g.objects(x, *p).collect()
                };
                dedup(&mut out);
                return out.into();
            }
            Path::Inverse(q) => return self.values(q, x, !inv),
            Path::Invalid => return Rc::from([]),
            _ => {}
        }
        let key = (path as *const Path as usize, x, inv);
        if let Some(v) = self.memo.get(&key) {
            return v.clone();
        }
        if self.halted() {
            return Rc::from([]);
        }
        let mut out = match path {
            Path::Sequence(ps) => {
                let mut cur = vec![x];
                let steps: Box<dyn Iterator<Item = &Path>> = if inv {
                    Box::new(ps.iter().rev())
                } else {
                    Box::new(ps.iter())
                };
                for q in steps {
                    let mut next: Vec<Id> = Vec::new();
                    for y in cur {
                        let vs = self.values(q, y, inv);
                        self.charge(vs.len() + 1);
                        next.extend_from_slice(&vs);
                    }
                    dedup(&mut next);
                    cur = next;
                }
                cur
            }
            Path::Alternative(ps) => {
                let mut out = Vec::new();
                for q in ps {
                    out.extend_from_slice(&self.values(q, x, inv));
                }
                self.charge(out.len() + 1);
                out
            }
            // Already without duplicates.
            Path::ZeroOrMore(q) => {
                let out = self.closure(q, x, inv, true);
                return self.remember(key, out);
            }
            Path::OneOrMore(q) => {
                let out = self.closure(q, x, inv, false);
                return self.remember(key, out);
            }
            Path::ZeroOrOne(q) => {
                let mut out = vec![x];
                out.extend_from_slice(&self.values(q, x, inv));
                self.charge(out.len());
                out
            }
            Path::Predicate(_) | Path::Inverse(_) | Path::Invalid => unreachable!("handled above"),
        };
        dedup(&mut out);
        self.remember(key, out)
    }

    /// `values` as the answer for `key`, kept for the next ask (unless a
    /// stop cut it short: that is not the answer).
    fn remember(&mut self, key: (usize, Id, bool), values: Vec<Id>) -> Rc<[Id]> {
        let out: Rc<[Id]> = values.into();
        if !self.halted() {
            if self.memo_ids + out.len() > MEMO_IDS {
                self.memo.clear();
                self.memo_ids = 0;
            }
            self.memo_ids += out.len() + 1;
            self.memo.insert(key, out.clone());
        }
        out
    }

    /// The nodes one step of `q` from `x` reaches, added to `into`.
    fn step(&mut self, q: &Path, x: Id, inv: bool, into: &mut Vec<Id>) {
        match q {
            Path::Predicate(p) if inv => into.extend(self.g.subjects(*p, x)),
            Path::Predicate(p) => into.extend(self.g.objects(x, *p)),
            _ => into.extend_from_slice(&self.values(q, x, inv)),
        }
    }

    fn closure(&mut self, q: &Path, x: Id, inv: bool, with_self: bool) -> Vec<Id> {
        let mut seen = FxHashSet::default();
        let mut out = Vec::new();
        if with_self {
            seen.insert(x);
            out.push(x);
        }
        let mut frontier = Vec::new();
        self.step(q, x, inv, &mut frontier);
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for y in frontier {
                self.charge(1);
                if self.halted() {
                    return out;
                }
                if seen.insert(y) {
                    out.push(y);
                    self.step(q, y, inv, &mut next);
                }
            }
            frontier = next;
        }
        out
    }

    /// `class` and its subclasses (rdfs:subClassOf*, backwards): walked
    /// once per class asked for, each node a step.
    fn subclasses(&mut self, class: Id) -> Rc<FxHashSet<Id>> {
        if let Some(s) = self.subclasses.get(&class) {
            return s.clone();
        }
        let sub = vocab::get().sub_class_of;
        let mut seen = FxHashSet::default();
        let mut todo = vec![class];
        while let Some(x) = todo.pop() {
            #[cfg(test)]
            CLASS_NODES_WALKED.with(|c| c.set(c.get() + 1));
            self.charge(1);
            if seen.insert(x) {
                todo.extend(self.g.subjects(sub, x));
            }
        }
        let s = Rc::new(seen);
        // A walk a stop cut short is not the answer.
        if !self.halted() {
            self.subclasses.insert(class, s.clone());
        }
        s
    }

    /// Whether `x` is a SHACL instance of `class`.
    fn is_instance(&mut self, x: Id, class: Id) -> bool {
        let subclasses = self.subclasses(class);
        self.g
            .objects(x, vocab::get().rdf_type)
            .any(|t| subclasses.contains(&t))
    }

    fn compare(&self, a: Id, b: Id) -> Option<Ordering> {
        let (la, da, _) = self.g.term(a).literal()?;
        let (lb, db, _) = self.g.term(b).literal()?;
        literal::compare((&da, la), (&db, lb))
    }

    fn text(&self, x: Id) -> Option<&str> {
        match self.g.term(x) {
            Term::Iri(i) => Some(i.as_str()),
            t => t.literal().map(|l| l.0),
        }
    }

    /// Whether `focus` conforms to shape `si`, `None` when that is unknown.
    /// A known answer is kept; an unknown one only for the root focus node
    /// being validated, where it counts as unknown each time.
    fn conforms(&mut self, si: ShapeIx, focus: Id) -> Option<bool> {
        let key = (si, focus);
        if let Some(&(c, provisional)) = self.conforms.get(&key) {
            self.assumed += u64::from(provisional);
            return Some(c);
        }
        if self.unknown.contains(&key) {
            self.unknowns += 1;
            return None;
        }
        let mut tmp = Vec::new();
        let recursive = self.stack.contains(&key);
        let assumed = self.assumed;
        self.asked += 1;
        let verdict = self.check(si, focus, &mut Sink::new(&mut tmp, 1));
        self.asked -= 1;
        let answer = match verdict {
            Verdict::Conforms => Some(true),
            Verdict::Violates => Some(false),
            Verdict::Unknown => None,
        };
        match answer {
            // A recursive reference conforms only while the outer check runs.
            Some(_) if recursive => {}
            Some(ok) => {
                let provisional = self.assumed != assumed;
                self.conforms.insert(key, (ok, provisional));
                if provisional {
                    self.provisional.push(key);
                }
            }
            None => {
                self.unknown.insert(key);
            }
        }
        answer
    }

    /// `f`'s answer. A known one stands whatever unknown answers were met
    /// on the way: they do not make the enclosing check unknown.
    fn settled<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let unknowns = self.unknowns;
        let answer = f(self);
        if answer.is_some() {
            self.unknowns = unknowns;
        }
        answer
    }

    /// Whether `x` conforms to all of `shapes`; stops at one it does not
    /// conform to.
    fn conforms_to_all(&mut self, shapes: &[ShapeIx], x: Id) -> Option<bool> {
        let mut answer = Some(true);
        for &s in shapes {
            match self.conforms(s, x) {
                Some(true) => {}
                Some(false) => return Some(false),
                None => answer = None,
            }
        }
        answer
    }

    /// Whether `x` conforms to any of `shapes` but `but`; stops at one it
    /// conforms to.
    fn conforms_to_any(&mut self, shapes: &[ShapeIx], but: Option<ShapeIx>, x: Id) -> Option<bool> {
        let mut answer = Some(false);
        for &s in shapes.iter().filter(|&&s| Some(s) != but) {
            match self.conforms(s, x) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => answer = None,
            }
        }
        answer
    }

    /// Whether `x` conforms to exactly one of `shapes`; stops at a second.
    fn conforms_to_one(&mut self, shapes: &[ShapeIx], x: Id) -> Option<bool> {
        let (mut yes, mut open) = (0, 0);
        for &s in shapes {
            match self.conforms(s, x) {
                Some(true) => yes += 1,
                Some(false) => {}
                None => open += 1,
            }
            if yes > 1 {
                return Some(false);
            }
        }
        match (yes, open) {
            (1, 0) => Some(true),
            (0, 0) => Some(false),
            _ => None,
        }
    }

    /// Validate `focus` against shape `si`, adding its results to `sink`
    /// until it is full. A check that halted is unknown, as its values may
    /// be partial; else one that added a result violates; else one that met
    /// an unknown answer it did not settle is unknown.
    fn check(&mut self, si: ShapeIx, focus: Id, sink: &mut Sink) -> Verdict {
        let shapes = self.shapes;
        let shape = &shapes[si as usize];
        if self.halted() {
            return Verdict::Unknown;
        }
        self.spend_check();
        #[cfg(test)]
        SHAPE_CHECKS.with(|c| c.set(c.get() + 1));
        if self.halted() {
            return Verdict::Unknown;
        }
        if shape.deactivated {
            return Verdict::Conforms;
        }
        if let Some(outer) = self.stack.iter().position(|&at| at == (si, focus)) {
            self.relied |= 1 << outer;
            self.assumed += 1;
            return Verdict::Conforms;
        }
        if self.stack.len() > MAX_DEPTH {
            self.fail_with(
                shape.node,
                None,
                format!(
                    "shapes are nested deeper than {MAX_DEPTH} levels here (sh:node, sh:property, sh:and ... through the data): results below this depth are missing"
                ),
                FailureKind::Cut,
            );
            return Verdict::Unknown;
        }
        let unknowns = self.unknowns;
        if shape.incomplete {
            self.unknowns += 1;
        }
        let taken = sink.taken();
        let logged = self.provisional.len();
        self.stack.push((si, focus));
        let values = Values::new(match &shape.path {
            None => Rc::from([focus]),
            Some(p) => self.values(p, focus, false),
        });
        for (c, param) in &shape.constraints {
            self.constraint(shape, c, *param, focus, &values, sink);
            if self.halted() || sink.full() {
                break;
            }
        }
        self.stack.pop();
        let verdict = if self.halted() {
            Verdict::Unknown
        } else if sink.taken() > taken {
            // Known, whatever else was unknown.
            self.unknowns = unknowns;
            Verdict::Violates
        } else if self.unknowns != unknowns {
            Verdict::Unknown
        } else {
            Verdict::Conforms
        };
        // With no check relied on and no answer logged, there is nothing to
        // settle: a shape graph without recursion never pays for it.
        if self.relied != 0 || !self.provisional.is_empty() {
            self.settle(si, focus, logged, verdict);
        }
        verdict
    }

    /// After the check of `si` on `focus` gave `verdict`: when it was relied
    /// on and does not conform, the answers logged since `logged` took it to
    /// conform and are dropped; at the root, the answers still logged stay.
    fn settle(&mut self, si: ShapeIx, focus: Id, logged: usize, verdict: Verdict) {
        #[cfg(test)]
        SETTLED.with(|c| c.set(c.get() + 1));
        let depth = 1 << self.stack.len();
        let relied = self.relied & depth != 0;
        self.relied &= !depth;
        // The answers found since then took it to conform.
        if relied && verdict != Verdict::Conforms {
            for key in self.provisional.drain(logged..) {
                self.conforms.remove(&key);
            }
            // It does not conform, whoever asks. Where that is new, the
            // root focus node is checked again with it known. When it
            // rested on an outer check still running, that check's failure
            // withdraws it, as any answer logged since: it is known only
            // once the root check ends with it still there.
            let key = (si, focus);
            if verdict == Verdict::Violates
                && self.asked == 0
                && !matches!(self.conforms.get(&key), Some((false, _)))
            {
                let outer = self.relied & (depth - 1) != 0;
                self.conforms.insert(key, (false, outer));
                if outer {
                    self.provisional.push(key);
                } else {
                    self.again = true;
                }
            }
        }
        if self.stack.is_empty() {
            // The checks the others rested on conform: they stay. A failure
            // among them is now known: each pass that learns one is
            // followed by another, and a pass that learns none is the last.
            for key in std::mem::take(&mut self.provisional) {
                if let Some(answer) = self.conforms.get_mut(&key) {
                    self.again |= answer.1 && !answer.0;
                    answer.1 = false;
                }
            }
        }
    }

    /// Validate root focus node `focus` against root shape `si`: its
    /// results go to `out`, at most `room` of them, without those `known`
    /// names. Whether there are more.
    fn validate(
        &mut self,
        si: ShapeIx,
        focus: Id,
        out: &mut Vec<ValidationResult>,
        room: usize,
        known: Option<&dyn Fn(&ValidationResult) -> bool>,
    ) -> bool {
        self.checks = self.budget.checks;
        let before = out.len();
        loop {
            // An unknown answer may have rested on a check that has failed
            // since: each pass asks again.
            crate::rdf::graph::clear_small(&mut self.unknown);
            self.again = false;
            let mut sink = Sink::new(out, room).known(known);
            self.check(si, focus, &mut sink);
            let full = sink.full();
            // A check that was relied on does not conform: with that known,
            // the checks that asked give their true answers. Each pass
            // knows one more such check, so the passes end.
            if !self.again || self.halted() {
                return full;
            }
            out.truncate(before);
        }
    }

    fn constraint(
        &mut self,
        shape: &Shape,
        c: &C,
        param: u32,
        focus: Id,
        values: &Values,
        sink: &mut Sink,
    ) {
        let g = self.g;
        let result = |value: Option<Id>, path: Option<Path>| ValidationResult {
            focus,
            path: path.or_else(|| shape.path.clone()),
            value,
            shape: shape.node,
            component: c.component(),
            severity: shape.severity,
            messages: shape.messages.clone(),
            computed_messages: Vec::new(),
            constraint: None,
            computed_value: None,
            param,
        };
        // A result for each value that `bad` says fails.
        let flag = |run: &mut Self, sink: &mut Sink, bad: &dyn Fn(&Self, Id) -> bool| {
            run.each(values, sink, |run, x, sink| {
                if bad(run, x) {
                    sink.push(result(Some(x), None));
                }
            });
        };
        // A result for each value that `of` says does not conform to
        // `shapes` together. A value violates only on a known answer: a
        // check that halted has none.
        let combined = |run: &mut Self,
                        sink: &mut Sink,
                        shapes: &[ShapeIx],
                        of: fn(&mut Self, &[ShapeIx], Id) -> Option<bool>| {
            run.each(values, sink, |run, x, sink| {
                if let Some(false) = run.settled(|run| of(run, shapes, x)) {
                    sink.push(result(Some(x), None));
                }
            });
        };
        match c {
            C::Class(class) => self.each(values, sink, |run, x, sink| {
                if !run.is_instance(x, *class) && !run.halted() {
                    sink.push(result(Some(x), None));
                }
            }),
            C::Datatype(dt) => flag(self, sink, &|run, x| {
                !g.term(x)
                    .literal()
                    .is_some_and(|(lex, d, _)| d == *dt && literal::well_formed(&d, lex, run.json))
            }),
            C::NodeKind(bits) => flag(self, sink, &|_, x| kind_bits(g.term(x)) & bits == 0),
            C::MinCount(n) => {
                if (values.len() as u64) < *n {
                    sink.push(result(None, None));
                }
            }
            C::MaxCount(n) => {
                if values.len() as u64 > *n {
                    sink.push(result(None, None));
                }
            }
            C::Range(bound, b) => flag(self, sink, &|run, x| {
                let ord = run.compare(x, *b);
                !match bound {
                    Bound::MinExclusive => ord == Some(Ordering::Greater),
                    Bound::MinInclusive => matches!(ord, Some(Ordering::Greater | Ordering::Equal)),
                    Bound::MaxExclusive => ord == Some(Ordering::Less),
                    Bound::MaxInclusive => matches!(ord, Some(Ordering::Less | Ordering::Equal)),
                }
            }),
            C::MinLength(n) => flag(self, sink, &|run, x| {
                run.text(x).is_none_or(|s| (s.chars().count() as u64) < *n)
            }),
            C::MaxLength(n) => flag(self, sink, &|run, x| {
                run.text(x).is_none_or(|s| s.chars().count() as u64 > *n)
            }),
            C::Pattern(re) => flag(self, sink, &|run, x| {
                matches!(g.term(x), Term::Blank(_)) || run.text(x).is_none_or(|s| !re.is_match(s))
            }),
            C::LanguageIn(ranges) => flag(self, sink, &|_, x| {
                !g.term(x)
                    .literal()
                    .and_then(|l| l.2)
                    .is_some_and(|tag| ranges.iter().any(|r| lang_matches(&tag, r)))
            }),
            C::UniqueLang => {
                let mut counts: FxHashMap<String, u32> = FxHashMap::default();
                self.each(values, sink, |run, x, _| {
                    run.charge(1);
                    if let Some(tag) = g.term(x).literal().and_then(|l| l.2) {
                        *counts.entry(tag.to_ascii_lowercase()).or_default() += 1;
                    }
                });
                if self.halted() {
                    return;
                }
                let repeated = counts.values().filter(|&&n| n > 1).count();
                for _ in 0..repeated.min(sink.room()) {
                    sink.push(result(None, None));
                }
            }
            C::Equals(p) => {
                let others: Vec<Id> = g.objects(focus, *p).collect();
                let in_others: FxHashSet<Id> = others.iter().copied().collect();
                let mut in_values = FxHashSet::default();
                self.each(values, sink, |_, x, sink| {
                    in_values.insert(x);
                    if !in_others.contains(&x) {
                        sink.push(result(Some(x), None));
                    }
                });
                if self.halted() || sink.full() {
                    return;
                }
                self.each(&Values::new(others), sink, |_, o, sink| {
                    if !in_values.contains(&o) {
                        sink.push(result(Some(o), None));
                    }
                });
            }
            C::Disjoint(p) => {
                let others: FxHashSet<Id> = g.objects(focus, *p).collect();
                flag(self, sink, &|_, x| others.contains(&x));
            }
            // Every value against every other: each pair a step.
            C::LessThan(p, or_equal) => {
                let others = Values::new(g.objects(focus, *p).collect::<Vec<_>>());
                self.each(values, sink, |run, x, sink| {
                    run.each(&others, sink, |run, o, sink| {
                        run.charge(1);
                        let ord = run.compare(x, o);
                        let ok = ord == Some(Ordering::Less)
                            || (*or_equal && ord == Some(Ordering::Equal));
                        if !ok {
                            sink.push(result(Some(x), None));
                        }
                    });
                });
            }
            C::Not(s) => self.each(values, sink, |run, x, sink| {
                if let Some(true) = run.conforms(*s, x) {
                    sink.push(result(Some(x), None));
                }
            }),
            C::And(ss) => combined(self, sink, ss, Self::conforms_to_all),
            C::Or(ss) => combined(self, sink, ss, |run, ss, x| {
                run.conforms_to_any(ss, None, x)
            }),
            C::Xone(ss) => combined(self, sink, ss, Self::conforms_to_one),
            C::Node(s) => self.each(values, sink, |run, x, sink| {
                if let Some(false) = run.conforms(*s, x) {
                    sink.push(result(Some(x), None));
                }
            }),
            C::Property(s) => self.each(values, sink, |run, x, sink| {
                run.check(*s, x, sink);
            }),
            C::Qualified {
                shape: q,
                siblings,
                count,
                max,
            } => {
                // Values that conform to `q` and to no sibling: known, and
                // unknown.
                let (mut known, mut unknown) = (0u64, 0u64);
                let mark = self.unknowns;
                self.each(values, sink, |run, x, _| {
                    let counts = run.settled(|run| {
                        let shape = run.conforms(*q, x);
                        if shape == Some(false) {
                            return shape;
                        }
                        match run.conforms_to_any(siblings, Some(*q), x) {
                            Some(true) => Some(false),
                            Some(false) => shape,
                            None => None,
                        }
                    });
                    match counts {
                        Some(true) => known += 1,
                        Some(false) => {}
                        None => unknown += 1,
                    }
                });
                if self.halted() {
                    return;
                }
                let at_least = known;
                let at_most = known + unknown;
                let (violates, settled) = if *max {
                    (at_least > *count, at_least > *count || at_most <= *count)
                } else {
                    (at_most < *count, at_most < *count || at_least >= *count)
                };
                if violates {
                    sink.push(result(None, None));
                }
                if settled {
                    self.unknowns = mark;
                }
            }
            // Each value's triples: each a step.
            C::Closed(allowed) => self.each(values, sink, |run, x, sink| {
                for (_, t) in g.out(x).filter(|t| !g.is_repeat(t.0)) {
                    run.charge(1);
                    if run.halted() || sink.full() {
                        return;
                    }
                    if !allowed.contains(&t.p) {
                        sink.push(result(Some(t.o), Some(Path::Predicate(t.p))));
                    }
                }
            }),
            C::HasValue(h) => {
                if !values.contains(*h) {
                    sink.push(result(None, None));
                }
            }
            C::In(set) => flag(self, sink, &|_, x| !set.contains(&x)),
            C::Sparql(check) => self.sparql(shape, check, param, focus, values, sink),
        }
    }

    fn fail(&mut self, node: Id, message: String) {
        self.fail_with(node, None, message, FailureKind::Query);
    }

    /// Records a failure: an unknown answer (counted each time, as it is
    /// recorded once).
    fn fail_with(&mut self, node: Id, triple: Option<u32>, message: String, kind: FailureKind) {
        self.unknowns += 1;
        let f = Failure {
            node,
            triple,
            message,
            kind,
        };
        if !self.failures.contains(&f) {
            self.failures.push(f);
        }
    }

    /// What a query that gave no answer means for `node`'s validation.
    fn query_failed(&mut self, node: Id, why: Fail) {
        match why {
            Fail::Cancelled => self.stop(),
            Fail::TooMany => {}
            Fail::Failed(message) => self.fail(node, message),
        }
    }

    /// Runs a SPARQL check on `focus`: a SELECT query once, an ASK query once
    /// per value node. It stops once kept solutions fill `sink`; `?failure`
    /// and already-known rows do not take room, and each row read spends a
    /// step.
    fn sparql(
        &mut self,
        shape: &Shape,
        check: &Check,
        param: u32,
        focus: Id,
        values: &Values,
        sink: &mut Sink,
    ) {
        let Some(ix) = self.ix else { return };
        let g = self.g;
        let var = Variable::new_unchecked;
        let mut base: Vec<(Variable, RdfTerm)> = vec![
            (var("this"), ix.term(focus)),
            (var("currentShape"), ix.term(shape.node)),
            (
                var("shapesGraph"),
                NamedNode::new_unchecked(sparql::SHAPES_GRAPH).into(),
            ),
        ];
        base.extend(
            check
                .bindings
                .iter()
                .map(|(v, id)| (v.clone(), ix.term(*id))),
        );
        let fill = |lookup: &dyn Fn(&str) -> Option<RdfTerm>| -> Vec<(String, Option<Iri>)> {
            check
                .messages
                .iter()
                .filter_map(|&m| g.term(m).literal())
                .map(|(text, _, lang)| (sparql::fill(text, lookup), lang))
                .collect()
        };
        let result = |value: Option<Id>, path: Option<Path>, computed| ValidationResult {
            focus,
            path,
            value,
            computed_value: None,
            shape: shape.node,
            component: check.component,
            severity: shape.severity,
            messages: check.messages.clone(),
            computed_messages: computed,
            constraint: check.constraint,
            param,
        };
        let query = |run: &mut Self, value: Option<Id>, sink: &mut Sink| {
            if (run.cancel)() {
                run.stop();
                return;
            }
            if run.halted() || sink.full() {
                return;
            }
            let room = sink.room();
            let mut bindings = base.clone();
            if let Some(x) = value {
                bindings.push((var("value"), ix.term(x)));
            }
            let lookup_base = |n: &str| {
                bindings
                    .iter()
                    .find(|b| b.0.as_str() == n)
                    .map(|b| b.1.clone())
            };
            let answer = match value {
                None => run.batched(ix, shape, check, focus, &base[1..]),
                Some(_) => None,
            };
            if run.halted() {
                return;
            }
            let mut kept = Vec::new();
            let mut failed = false;
            let mut known = 0;
            // Rows are read until `kept` fills `sink`'s room (past that they
            // are left unread and `sink` overflows as usual). `?failure` and
            // already-known rows do not count toward `room`, and each row read
            // spends a step so skipped rows cannot run without bound; results
            // reach `sink` only if the query succeeds.
            let mut take = |run: &mut Self, sol: &QuerySolution| -> ControlFlow<()> {
                run.charge(1);
                if run.halted() {
                    return ControlFlow::Break(());
                }
                // The boolean true, in either of its forms.
                if matches!(sol.get("failure"), Some(RdfTerm::Literal(l))
                    if matches!(l.value(), "true" | "1")
                        && l.datatype().as_str() == vocab::get().xsd_boolean.as_str())
                {
                    failed = true;
                    return ControlFlow::Continue(());
                }
                let (value, computed_value) = match sol.get("value") {
                    Some(t) => match ix.id(t) {
                        Some(id) => (Some(id), None),
                        None => (None, Some(t.clone())),
                    },
                    None => (shape.path.is_none().then_some(focus), None),
                };
                let path = match sol.get("path") {
                    Some(RdfTerm::NamedNode(n)) => Some(Path::Predicate(Iri::intern(n.as_str()))),
                    _ => shape.path.clone(),
                };
                let computed = match sol.get("message") {
                    Some(RdfTerm::Literal(l)) => {
                        vec![(l.value().to_string(), l.language().map(Iri::intern))]
                    }
                    _ => fill(&|n: &str| sol.get(n).cloned().or_else(|| lookup_base(n))),
                };
                let r = ValidationResult {
                    computed_value,
                    ..result(value, path, computed)
                };
                if sink.is_known(&r) {
                    known += 1;
                    return ControlFlow::Continue(());
                }
                kept.push(r);
                if kept.len() == room {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            let answer = match answer {
                Some(rows) => {
                    for sol in &rows {
                        if take(run, sol).is_break() {
                            break;
                        }
                    }
                    Ok(Answer::Solutions)
                }
                None => {
                    #[cfg(test)]
                    QUERIES_RUN.with(|c| c.set((c.get().0 + 1, c.get().1)));
                    let ev = run.ev;
                    ev.run(ix, &check.query, bindings.clone(), |sol| take(run, &sol))
                }
            };
            match answer {
                Err(why) => run.query_failed(check.source, why),
                Ok(Answer::Boolean(true)) => {}
                Ok(Answer::Boolean(false)) => {
                    sink.push(result(value, shape.path.clone(), fill(&lookup_base)));
                }
                Ok(Answer::Solutions) => {
                    if run.halted() {
                        return;
                    }
                    if failed {
                        run.fail(check.source, "a solution bound ?failure to true".into());
                    }
                    if known > 0 {
                        sink.take_known(known);
                    }
                    for r in kept {
                        sink.push_new(r);
                    }
                }
            }
        };
        if check.ask {
            self.each(values, sink, |run, x, sink| query(run, Some(x), sink));
        } else {
            query(self, None, sink);
        }
    }

    fn set_batch(&mut self, mut focus: Vec<Id>) {
        dedup(&mut focus);
        self.in_batch = focus.iter().copied().collect();
        self.batch = focus;
        self.batched.clear();
    }

    /// The solutions of `check` for `focus` from one run for the whole
    /// batch (with `constants` pre-bound), when `focus` is in it and the
    /// check can run that way. The run is kept for the other focus nodes,
    /// so it may give as many solutions as a collecting check keeps, whoever
    /// asks first (a nested check needs only one, and would otherwise make
    /// every batch of two or more too many).
    fn batched(
        &mut self,
        ix: &Index,
        shape: &Shape,
        check: &Check,
        focus: Id,
        constants: &[(Variable, RdfTerm)],
    ) -> Option<Vec<QuerySolution>> {
        if !check.batch
            || self.batch.len() < self.min_batch
            || sparse(self.batch.len(), self.g.len())
            || !self.in_batch.contains(&focus)
        {
            return None;
        }
        let key = (shape.node, check as *const Check);
        let max = self.budget.results + 1;
        let found = self.batched.entry(key).or_insert_with(|| {
            #[cfg(test)]
            QUERIES_RUN.with(|c| c.set((c.get().0, c.get().1 + 1)));
            match self
                .ev
                .run_batch(ix, &check.query, constants, &self.batch, max)
            {
                Some(Ok(map)) => Some(map),
                Some(Err(Fail::Cancelled)) => {
                    // Fields, not `stop`: `batched` is borrowed.
                    self.stopped = true;
                    self.halt = true;
                    None
                }
                // Too many solutions, a failure, or a query that cannot be
                // batched: the focus nodes run one by one.
                _ => None,
            }
        });
        // Taken: a second check of the same focus node runs on its own.
        found.as_mut()?.remove(&focus)
    }

    /// The focus nodes a SPARQL-based target (`sh:target` with `sh:select`,
    /// stated by triple `i`) selects: the values of `?this`. A target with
    /// no query, and nodes the data graph does not hold, are failures.
    fn sparql_target(&mut self, i: u32, target: Id, out: &mut Vec<Id>) {
        let Some(ix) = self.ix else { return };
        let g = self.g;
        if g.objects(target, vocab::get().deactivated)
            .any(|d| matches!(g.term(d).literal(), Some(("true", _, _))))
        {
            return;
        }
        let query = match prepare(g, target, false, None, &Role::Target) {
            None => {
                let f = Failure {
                    node: target,
                    triple: Some(i),
                    message: "sh:target has no sh:select (SPARQL target types are not supported): it selects no focus nodes".into(),
                    kind: FailureKind::Cut,
                };
                if !self.failures.contains(&f) {
                    self.failures.push(f);
                }
                return;
            }
            Some(Err(f)) => return self.failures.push(f),
            Some(Ok((query, _))) => query,
        };
        let graph = NamedNode::new_unchecked(sparql::SHAPES_GRAPH);
        let before = out.len();
        let mut count = 0;
        let mut more = false;
        let mut absent: FxHashSet<RdfTerm> = FxHashSet::default();
        let ev = self.ev;
        match ev.run(
            ix,
            &query,
            vec![(Variable::new_unchecked("shapesGraph"), graph.into())],
            |sol| {
                if count == MAX_TARGETS {
                    more = true;
                    return ControlFlow::Break(());
                }
                count += 1;
                match sol.get("this").map(|t| (t, ix.id(t))) {
                    Some((_, Some(id))) => out.push(id),
                    Some((t, None)) => {
                        absent.insert(t.clone());
                    }
                    None => {}
                }
                ControlFlow::Continue(())
            },
        ) {
            Ok(Answer::Solutions) if more => self.fail_with(
                target,
                None,
                format!(
                    "the target selects more than {MAX_TARGETS} nodes: the rest are not validated"
                ),
                FailureKind::Cut,
            ),
            Ok(_) if !absent.is_empty() => self.fail_with(
                target,
                None,
                format!(
                    "the target selects {} node(s) not in the data graph: they are not validated",
                    absent.len()
                ),
                FailureKind::Cut,
            ),
            Ok(_) => {}
            Err(why) => {
                out.truncate(before);
                self.query_failed(target, why);
            }
        }
    }

    /// The focus nodes of shape `s`: its explicit targets, and itself as a
    /// class when it is one and is typed as a shape.
    fn focus_nodes(&mut self, s: &model::Shape) -> Vec<Id> {
        let g = self.g;
        let v = vocab::get();
        let node = s.node;
        let mut out = Vec::new();
        if (s.typed_node_shape || s.typed_property_shape) && self.is_class(node) {
            out.extend(self.instances(node));
        }
        // Its targets of every kind, in the order it states them.
        for &i in &s.params {
            let t = g.triple_at(i);
            let (p, o) = (t.p, t.o);
            if p == v.target_node {
                out.push(o);
            } else if p == v.target_class {
                out.extend(self.instances(o));
            } else if p == v.target_subjects_of {
                if let Some(pi) = g.as_iri(o) {
                    match self.among.as_deref() {
                        None => out.extend(g.with_p(pi).map(|t| t.s)),
                        Some(among) => out.extend(
                            among
                                .iter()
                                .copied()
                                .filter(|&n| g.out(n).any(|t| t.1.p == pi)),
                        ),
                    }
                }
            } else if p == v.target_objects_of
                && let Some(pi) = g.as_iri(o)
            {
                match self.among.as_deref() {
                    None => out.extend(g.with_p(pi).map(|t| t.o)),
                    Some(among) => out.extend(
                        among
                            .iter()
                            .copied()
                            .filter(|&n| g.incoming(n).any(|t| t.1.p == pi)),
                    ),
                }
            } else if p == v.target {
                self.sparql_target(i, o, &mut out);
            }
        }
        dedup(&mut out);
        out
    }

    /// Whether `node` is a class: a SHACL instance of `rdfs:Class` or
    /// `owl:Class`.
    fn is_class(&mut self, node: Id) -> bool {
        let v = vocab::get();
        [v.rdfs_class, v.owl_class]
            .into_iter()
            .filter_map(|c| self.g.iri(c))
            .any(|c| self.is_instance(node, c))
    }

    /// SHACL instances of `class`: typed with it or one of its subclasses.
    /// Each class walked is a step.
    fn instances(&mut self, class: Id) -> Vec<Id> {
        let v = vocab::get();
        let mut classes = FxHashSet::default();
        let mut todo = vec![class];
        let mut out = Vec::new();
        while let Some(c) = todo.pop() {
            self.charge(1);
            if classes.insert(c) {
                todo.extend(self.g.subjects(v.sub_class_of, c));
                if self.among.is_none() {
                    // Every typing triple, a repeat too: the focus nodes
                    // are kept once later, and this row can be long.
                    let typed = self.g.incoming(c).filter(|t| t.1.p == v.rdf_type);
                    out.extend(typed.map(|t| t.1.s));
                }
            }
        }
        #[cfg(test)]
        TARGETS_LOOKED_AT
            .with(|c| c.set(c.get() + self.among.as_ref().map_or(out.len(), |a| a.len())));
        if let Some(among) = self.among.as_deref() {
            // Only those nodes can be focus nodes: which of them have the type.
            out.extend(
                among
                    .iter()
                    .copied()
                    .filter(|&n| self.g.objects(n, v.rdf_type).any(|t| classes.contains(&t))),
            );
        }
        out
    }
}

/// What makes a shape one validation starts from, in the order it visits
/// them: the target predicates, then the shape classes.
fn root_kinds() -> [Iri; 7] {
    let v = vocab::get();
    [
        v.target_class,
        v.target_node,
        v.target_subjects_of,
        v.target_objects_of,
        v.target,
        v.node_shape,
        v.property_shape,
    ]
}

/// The shapes validation starts from, those with a target or a shape type
/// ([`root_kinds`]), in the order it visits them: by kind, and within a kind
/// in the order the graph's indexes list the triples that say so (an
/// overlay's own first, then the base's, each by number; see
/// [`Graph::overlay`]).
fn roots<'m>(g: &Graph, model: &'m Shapes) -> Vec<&'m model::Shape> {
    let v = vocab::get();
    let kinds = root_kinds();
    let kind = |i: Iri| kinds.iter().position(|&k| k == i);
    let own_from = g.added().next().map_or(g.len() as u32, |(t, _)| t);
    // (kind, from the base, triple number, shape).
    let mut keyed: Vec<(usize, bool, u32, usize)> = Vec::new();
    for (si, s) in model.shapes.iter().enumerate() {
        for &t in s.targets.iter().chain(&s.sparql_targets) {
            if let Some(k) = kind(g.triple_at(t).p) {
                keyed.push((k, t < own_from, t, si));
            }
        }
        for &(t, property) in &s.typed {
            let class = if property {
                v.property_shape
            } else {
                v.node_shape
            };
            if let Some(k) = kind(class) {
                keyed.push((k, t < own_from, t, si));
            }
        }
    }
    keyed.sort_unstable();
    let mut seen = FxHashSet::default();
    keyed
        .into_iter()
        .filter(|k| seen.insert(k.3))
        .map(|k| &model.shapes[k.3])
        .collect()
}

/// Whether anything validation acts on is declared: a target (`sh:targetClass`,
/// `sh:targetNode`, `sh:targetSubjectsOf`, `sh:targetObjectsOf`, `sh:target`)
/// or a typed shape, where `used` says whether an IRI occurs. The one answer
/// for a graph ([`validate_report`], see [`roots`]) and for a document
/// (`has_shapes` in the editor's SHACL feature).
pub(crate) fn acts_on(used: &dyn Fn(Iri) -> bool) -> bool {
    root_kinds().into_iter().any(used)
}

/// Validate `g` against the shapes in it. `cancelled` is polled between
/// focus nodes, between SPARQL queries, every few thousand steps and values
/// looked at, and inside a running query; a run it
/// stops returns `None`. `json` says whether a text is JSON, for `rdf:JSON`;
/// `now` is the time, for the SPARQL time limit.
/// The [`Failure`]s are the queries and shapes that could not be validated.
///
/// With `among` (sorted), only those nodes are focus nodes of the shapes that
/// target them, and the targets are found among them rather than by walking
/// the whole graph: a class target checks each node's types, a subject or
/// object target reads each node's triples. A SPARQL target is the
/// exception: its query runs over the graph, and its answers are then kept
/// to `among`.
///
/// Results come from validating those focus nodes, so a nested shape's
/// result can name a node outside `among` (a `sh:property` inside a
/// property shape reports on the value it reaches): keep every result, not
/// only those whose focus node is among the nodes. A node outside `among`
/// that a shape targets is not validated, even when a change to a node in
/// `among` breaks that shape there (a parent whose property points at a
/// changed node): add such nodes to `among`, or validate with `None`.
pub fn validate_report(
    g: &Graph,
    cancelled: &(impl Fn() -> bool + Send + Sync + Clone + 'static),
    among: Option<&[Id]>,
    json: fn(&str) -> bool,
    now: fn() -> Duration,
) -> Option<Report> {
    report_over(
        g,
        Arc::new(cancelled.clone()),
        among,
        MIN_BATCH,
        Budget::default(),
        json,
        now,
    )
}

/// Which focus nodes a run validates.
#[derive(Clone, Copy)]
enum Focus<'a> {
    /// Every focus node of the graph.
    All,
    /// Only these nodes (sorted); the targets are found among them
    /// ([`validate_report`]).
    Only(&'a [Id]),
    /// A dataset read over a shared graph ([`Graph::overlay`]), and what it
    /// adds: the results the dataset can change. A shape's focus nodes are
    /// the nodes its own triples mention and the ones a walk back along its
    /// paths from them reaches ([`Report::reached_from`]); a shape that
    /// reads the graph without such a bound, or one the dataset changes
    /// everywhere, validates every focus node (the `scope` module says
    /// which).
    Dataset(Added<'a>),
}

/// The shapes of a graph compiled: the model, the compiled shapes, the
/// roots and what could not be compiled. Compiled once for a shared graph,
/// it serves each dataset read over it that adds no shape triple
/// ([`validate_dataset`]).
pub(crate) struct Compiled {
    model: Shapes,
    shapes: Vec<Shape>,
    /// The root shapes, in order: compiled, and their node.
    roots: Vec<(ShapeIx, Id)>,
    /// The nodes compiled as shapes.
    index: FxHashMap<Id, ShapeIx>,
    failures: Vec<Failure>,
    uses_sparql: bool,
    /// `sh:NodeShape`, `sh:PropertyShape`, `sh:ConstraintComponent` and
    /// their subclasses: a node typed with one is a shape or a component.
    shape_classes: FxHashSet<Id>,
    /// What each shape reads, as runs over datasets found it.
    reach: std::cell::RefCell<scope::Known>,
}

impl Compiled {
    /// Whether `node` is a shape: of the model, or compiled as one.
    fn is_shape(&self, node: Id) -> bool {
        self.model.get(node).is_some() || self.index.contains_key(&node)
    }

    /// Whether the shapes have a query, prepared or not.
    fn has_queries(&self) -> bool {
        self.uses_sparql || self.failures.iter().any(|f| f.kind == FailureKind::Query)
    }
}

/// The shapes of `g`, compiled.
pub(crate) fn compile(g: &Graph) -> Compiled {
    let model = Shapes::new(g);
    let mut comp = Compiler {
        g,
        model: &model,
        shapes: Vec::new(),
        index: FxHashMap::default(),
        pending: Vec::new(),
        components: components(g),
        failures: Vec::new(),
        qualified: FxHashMap::default(),
    };
    let roots: Vec<(ShapeIx, Id)> = roots(g, &model)
        .into_iter()
        .map(|s| (comp.shape(s.node), s.node))
        .collect();
    comp.build_pending();
    let Compiler {
        shapes,
        index,
        failures,
        ..
    } = comp;
    let uses_sparql = model.shapes.iter().any(|s| !s.sparql_targets.is_empty())
        || shapes
            .iter()
            .any(|s| s.constraints.iter().any(|c| matches!(c.0, C::Sparql(_))));
    let v = vocab::get();
    let shape_classes = [v.node_shape, v.property_shape, v.constraint_component]
        .into_iter()
        .flat_map(|c| model::subclasses(g, c))
        .collect();
    Compiled {
        model,
        shapes,
        roots,
        index,
        failures,
        uses_sparql,
        shape_classes,
        reach: std::cell::RefCell::default(),
    }
}

/// [`validate_report`] of every focus node, with the shapes of `g`
/// compiled already.
pub(crate) fn validate_compiled(
    g: &Graph,
    compiled: &Compiled,
    cancelled: &(impl Fn() -> bool + Send + Sync + Clone + 'static),
    json: fn(&str) -> bool,
    now: fn() -> Duration,
) -> Option<Report> {
    report_known(
        g,
        compiled,
        Arc::new(cancelled.clone()),
        Focus::All,
        MIN_BATCH,
        Budget::default(),
        None,
        json,
        now,
    )
}

/// The results a dataset read over a shared graph ([`Graph::overlay`]) can
/// change ([`Focus::Dataset`]), `among` being the nodes it mentions, leaving
/// out the results `known` names (those the shared graph's run found): they
/// do not count toward the result limit. The shapes are those `shared`
/// compiled from the shared graph, unless the dataset adds a shape triple
/// or a subclass (or there is no `shared`): then they are compiled again.
#[allow(clippy::too_many_arguments)]
pub(crate) fn validate_dataset(
    g: &Graph,
    shared: Option<&Compiled>,
    cancelled: &(impl Fn() -> bool + Send + Sync + Clone + 'static),
    among: &[Id],
    known: Option<&dyn Fn(&ValidationResult) -> bool>,
    json: fn(&str) -> bool,
    now: fn() -> Duration,
) -> Option<Report> {
    let fresh;
    let (compiled, added) = match shared.map(|c| (c, Added::new(g, c, among))) {
        Some((c, added)) if !added.changes_shapes() => (c, added),
        _ => {
            fresh = compile(g);
            let added = Added::new(g, &fresh, among);
            (&fresh, added)
        }
    };
    report_known(
        g,
        compiled,
        Arc::new(cancelled.clone()),
        Focus::Dataset(added),
        MIN_BATCH,
        Budget::default(),
        known,
        json,
        now,
    )
}

#[allow(clippy::too_many_arguments)]
fn report_over(
    g: &Graph,
    cancel: Cancel,
    among: Option<&[Id]>,
    min_batch: usize,
    budget: Budget,
    json: fn(&str) -> bool,
    now: fn() -> Duration,
) -> Option<Report> {
    let focus = among.map_or(Focus::All, Focus::Only);
    report_known(
        g,
        &compile(g),
        cancel,
        focus,
        min_batch,
        budget,
        None,
        json,
        now,
    )
}

#[allow(clippy::too_many_arguments)]
fn report_known(
    g: &Graph,
    compiled: &Compiled,
    cancel: Cancel,
    focus: Focus<'_>,
    min_batch: usize,
    budget: Budget,
    known: Option<&dyn Fn(&ValidationResult) -> bool>,
    json: fn(&str) -> bool,
    now: fn() -> Duration,
) -> Option<Report> {
    let shapes = &compiled.shapes;
    let uses_sparql = compiled.uses_sparql;
    let ix = uses_sparql.then(|| Index::new(g, Some(sparql::SHAPES_GRAPH)).with_blank_alias());
    let ev = sparql::Engine::new(cancel.clone(), now);
    let mut run = Run {
        g,
        shapes,
        stack: Vec::new(),
        relied: 0,
        assumed: 0,
        asked: 0,
        again: false,
        root: 0,
        subclasses: FxHashMap::default(),
        conforms: FxHashMap::default(),
        provisional: Vec::new(),
        unknown: FxHashSet::default(),
        memo: FxHashMap::default(),
        memo_ids: 0,
        ix: ix.as_ref(),
        ev: &ev,
        cancel,
        stopped: false,
        budget,
        steps: budget.steps,
        checks: budget.checks,
        since_poll: 0,
        exhausted: false,
        cut: false,
        halt: false,
        unknowns: 0,
        failures: compiled.failures.clone(),
        min_batch,
        among: None,
        batch: Vec::new(),
        in_batch: FxHashSet::default(),
        batched: FxHashMap::default(),
        json,
    };
    let added = match focus {
        Focus::Dataset(added) => Some(added),
        Focus::All | Focus::Only(_) => None,
    };
    let only: Option<Rc<[Id]>> = match focus {
        Focus::Only(nodes) => Some(Rc::from(nodes)),
        Focus::All | Focus::Dataset(_) => None,
    };
    let mut reaches = Reaches::default();
    reaches.known = compiled.reach.take();
    let mut reached_from = FxHashMap::default();
    let mut out = Vec::new();
    let mut capped = false;
    'shapes: for &(si, node) in &compiled.roots {
        let root = compiled.model.get(node).expect("a root is a shape");
        // Every node conforms, or every check is unknown (and the failure
        // that says why is already recorded): no focus node is looked for.
        let shape = &shapes[si as usize];
        if shape.deactivated || (shape.incomplete && shape.constraints.is_empty()) {
            continue;
        }
        run.root = si;
        let scope = match &added {
            Some(added) => run.scope(added, si, root, &mut reaches),
            None => None,
        };
        // The walk back from the dataset's nodes halted part way: its scope
        // is not one.
        if run.stopped {
            return None;
        }
        if run.exhausted {
            break;
        }
        let nodes = only
            .clone()
            .or_else(|| scope.as_ref().map(|s| s.nodes.clone()));
        let keep = |id: Id| {
            nodes
                .as_deref()
                .is_none_or(|n| n.binary_search(&id).is_ok())
        };
        run.among = nodes.clone();
        let focus_nodes = run.focus_nodes(root);
        run.set_batch(focus_nodes.iter().copied().filter(|&f| keep(f)).collect());
        for focus in focus_nodes {
            if (run.cancel)() {
                return None;
            }
            if !keep(focus) {
                continue;
            }
            let before = out.len();
            // Room for one more result than the budget keeps, to tell that
            // there are more. A known result takes none.
            capped = run.validate(si, focus, &mut out, budget.results + 1 - before, known);
            if run.stopped {
                return None;
            }
            if run.exhausted || run.cut {
                // The check ran out of steps part way: its values and the
                // shapes it asked about are partial, so what it found may be
                // false. The Cut failure says the rest is not validated.
                out.truncate(before);
            }
            if run.cut {
                // Its other focus nodes would likely cost as much: the next
                // root shape is validated.
                run.cut = false;
                run.halt = run.exhausted;
                capped = false;
                continue 'shapes;
            }
            if out.len() > before
                && let Some(&from) = scope.as_ref().and_then(|s| s.reached_from.get(&focus))
            {
                reached_from.entry(focus).or_insert(from);
            }
            if run.halted() || capped {
                break 'shapes;
            }
        }
    }
    if run.stopped {
        return None;
    }
    compiled.reach.replace(reaches.known);
    out.truncate(budget.results);
    let mut failures = run.failures;
    failures.dedup();
    Some(Report {
        results: out,
        failures,
        capped,
        reached_from,
    })
}

mod meter;
mod scope;

#[cfg(test)]
mod tests;
