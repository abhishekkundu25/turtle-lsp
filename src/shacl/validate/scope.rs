//! The focus nodes a dataset read over a shared graph ([`Graph::overlay`])
//! can change. A shape that reads only its focus node's own triples and
//! the value terms they reach keeps the dataset's own nodes; one that
//! reads further along its paths, or through nested shapes, also keeps the
//! nodes a walk back from them reaches; one whose reads have no bound
//! (SPARQL, a closure path, recursion), or one the dataset can change
//! everywhere (it adds shapes, or subclasses of a class the shape reads),
//! keeps every focus node.

use super::super::model::{self, Path};
use super::super::{SH, vocab};
use super::{C, Compiled, MAX_DEPTH, Run, Shape, ShapeIx};
use crate::rdf::graph::{Graph, Id};
use crate::syntax::Iri;
use rustc_hash::{FxHashMap, FxHashSet};
use std::rc::Rc;

/// The most nodes a walk back from a dataset's nodes reaches; past that the
/// shape keeps every focus node.
pub(super) const WALK_CAP: usize = 16_384;

/// The most rows the walks back from one dataset's nodes read in all; past
/// that each shape that walks keeps every focus node.
pub(super) const READ_CAP: usize = 8 * WALK_CAP;

/// What a dataset read over a shared graph adds.
#[derive(Clone, Copy)]
pub(super) struct Added<'r> {
    /// The nodes its triples mention, sorted.
    nodes: &'r [Id],
    /// It states a shape triple: a SHACL predicate or object (`a
    /// sh:NodeShape`), a triple of a shape's node, the type of a node that
    /// is a subclass of a SHACL shape or component class, or a cell of a
    /// list named by an IRI.
    shapes: bool,
    /// It states `rdfs:subClassOf`.
    subclasses: bool,
    /// It states `owl:imports`, which the prefix declarations of the
    /// shapes' queries follow, and they have one.
    imports: bool,
}

impl<'r> Added<'r> {
    /// What `g`'s own triples ([`Graph::added`]) add to the shapes
    /// `compiled` has, with `nodes` the nodes they mention.
    pub(super) fn new(g: &Graph, compiled: &Compiled, nodes: &'r [Id]) -> Added<'r> {
        let v = vocab::get();
        let mut typed: Option<FxHashSet<Id>> = None;
        let (mut shapes, mut subclasses, mut imports) = (false, false, false);
        for (i, t) in g.added() {
            if g.is_repeat(i) {
                continue;
            }
            subclasses |= t.p == v.sub_class_of;
            imports |= t.p == v.owl_imports;
            shapes = shapes
                || t.p.as_str().starts_with(SH)
                || g.as_iri(t.o).is_some_and(|o| o.starts_with(SH))
                || compiled.is_shape(t.s)
                || ((t.p == v.rdf_first || t.p == v.rdf_rest) && g.as_iri(t.s).is_some())
                || (t.p == v.rdf_type
                    && typed
                        .get_or_insert_with(|| {
                            [v.node_shape, v.property_shape, v.constraint_component]
                                .into_iter()
                                .flat_map(|c| model::subclasses(g, c))
                                .collect()
                        })
                        .contains(&t.o));
        }
        Added {
            nodes,
            shapes,
            subclasses,
            imports: imports && compiled.has_queries(),
        }
    }

    /// It can change the shapes: they are compiled again.
    pub(super) fn changes_shapes(&self) -> bool {
        self.shapes || self.subclasses || self.imports
    }
}

/// The focus nodes a dataset can change for one shape (sorted), and for
/// each of them past the dataset's own nodes, the one it was reached from.
pub(super) struct Scope {
    pub(super) nodes: Rc<[Id]>,
    pub(super) reached_from: Rc<FxHashMap<Id, Id>>,
}

/// What a check of a shape reads around its focus node.
#[derive(Default)]
pub(super) struct Reach {
    /// Path steps from the focus node to the farthest node whose triples it
    /// reads; `None` when it reads none (only the terms of its values).
    depth: Option<usize>,
    /// The steps of its paths and its nested shapes' paths: (predicate,
    /// backwards).
    steps: FxHashSet<(Iri, bool)>,
    /// It reads `sh:class`.
    class: bool,
}

impl Reach {
    fn reads(&mut self, depth: Option<usize>) {
        self.depth = self.depth.max(depth);
    }
}

/// The steps of `p` (backwards when `inv`) added to `steps`, and how many
/// it takes at most; `None` for a closure.
fn path_len(p: &Path, inv: bool, steps: &mut FxHashSet<(Iri, bool)>) -> Option<usize> {
    match p {
        Path::Predicate(i) => {
            steps.insert((*i, inv));
            Some(1)
        }
        Path::Inverse(q) => path_len(q, !inv, steps),
        Path::Sequence(ps) => ps
            .iter()
            .try_fold(0, |n, q| Some(n + path_len(q, inv, steps)?)),
        Path::Alternative(ps) => ps
            .iter()
            .try_fold(0, |n, q| Some(n.max(path_len(q, inv, steps)?))),
        Path::ZeroOrOne(q) => path_len(q, inv, steps),
        Path::ZeroOrMore(_) | Path::OneOrMore(_) => None,
        Path::Invalid => Some(0),
    }
}

/// What a walk back from a dataset's nodes found: the focus nodes it
/// reached and where from, `None` past a cap.
type Walked = Option<(Rc<[Id]>, Rc<FxHashMap<Id, Id>>)>;

/// A walk back from a dataset's nodes, by the depth and steps it took.
struct Walk {
    depth: usize,
    steps: FxHashSet<(Iri, bool)>,
    walked: Walked,
}

/// The reach of each shape asked for, and for one dataset, the walk back
/// from its nodes for each depth and steps asked for: kept.
#[derive(Default)]
pub(super) struct Reaches {
    /// What each shape reads: it depends on the shapes only, so it is kept
    /// with them ([`Compiled`]) from one dataset to the next.
    pub(super) known: Known,
    stack: Vec<ShapeIx>,
    walks: Vec<Walk>,
    /// The rows those walks read.
    rows: usize,
}

/// What each shape reads, by shape.
pub(super) type Known = FxHashMap<ShapeIx, Option<Rc<Reach>>>;

impl Reaches {
    /// What a check of shape `si` reads; `None` when it has no bound: a
    /// closure path, SPARQL, or a shape that refers to itself or is nested
    /// deeper than [`MAX_DEPTH`].
    fn of(&mut self, shapes: &[Shape], si: ShapeIx) -> Option<Rc<Reach>> {
        if let Some(r) = self.known.get(&si) {
            return r.clone();
        }
        if self.stack.contains(&si) || self.stack.len() > MAX_DEPTH {
            return None;
        }
        self.stack.push(si);
        let r = self.build(shapes, si).map(Rc::new);
        self.stack.pop();
        self.known.insert(si, r.clone());
        r
    }

    fn build(&mut self, shapes: &[Shape], si: ShapeIx) -> Option<Reach> {
        let shape = &shapes[si as usize];
        let mut r = Reach::default();
        if shape.deactivated {
            return Some(r);
        }
        let len = match &shape.path {
            None => 0,
            Some(p) => path_len(p, false, &mut r.steps)?,
        };
        // The triples of the nodes before the last step.
        r.reads(len.checked_sub(1));
        for (c, _) in &shape.constraints {
            match c {
                C::Datatype(_)
                | C::NodeKind(_)
                | C::MinCount(_)
                | C::MaxCount(_)
                | C::Range(..)
                | C::MinLength(_)
                | C::MaxLength(_)
                | C::Pattern(_)
                | C::LanguageIn(_)
                | C::UniqueLang
                | C::HasValue(_)
                | C::In(_) => {}
                // The focus node's own triples.
                C::Equals(_) | C::Disjoint(_) | C::LessThan(..) => r.reads(Some(0)),
                // Each value's triples.
                C::Class(_) => {
                    r.class = true;
                    r.reads(Some(len));
                }
                C::Closed(_) => r.reads(Some(len)),
                C::Not(s) | C::Node(s) | C::Property(s) => self.nested(shapes, *s, len, &mut r)?,
                C::And(ss) | C::Or(ss) | C::Xone(ss) => {
                    for &s in ss {
                        self.nested(shapes, s, len, &mut r)?;
                    }
                }
                C::Qualified {
                    shape, siblings, ..
                } => {
                    for &s in std::iter::once(shape).chain(siblings.iter()) {
                        self.nested(shapes, s, len, &mut r)?;
                    }
                }
                C::Sparql(_) => return None,
            }
        }
        Some(r)
    }

    /// `r` with what shape `s`, checked on values `len` steps away, reads.
    fn nested(&mut self, shapes: &[Shape], s: ShapeIx, len: usize, r: &mut Reach) -> Option<()> {
        let n = self.of(shapes, s)?;
        r.steps.extend(n.steps.iter().copied());
        r.class |= n.class;
        r.reads(n.depth.map(|d| len + d));
        Some(())
    }
}

impl Run<'_, '_, '_> {
    /// The focus nodes the dataset can change for root shape `si`; `None`
    /// when it can change any.
    pub(super) fn scope(
        &mut self,
        added: &Added,
        si: ShapeIx,
        root: &model::Shape,
        reaches: &mut Reaches,
    ) -> Option<Scope> {
        if added.shapes || !root.sparql_targets.is_empty() {
            return None;
        }
        let reach = reaches.of(self.shapes, si)?;
        if added.subclasses && (reach.class || self.class_targets(root)) {
            return None;
        }
        let (nodes, reached_from) = match reach.depth {
            None | Some(0) => (Rc::from(added.nodes), Rc::default()),
            Some(d) => self.walked(reaches, added.nodes, d, &reach.steps)?,
        };
        Some(Scope {
            nodes,
            reached_from,
        })
    }

    /// The walk back `depth` steps along `steps` from `from`, the dataset's
    /// nodes, as kept in `reaches` or made now. A walk stopped because
    /// validation halted is not kept.
    fn walked(
        &mut self,
        reaches: &mut Reaches,
        from: &[Id],
        depth: usize,
        steps: &FxHashSet<(Iri, bool)>,
    ) -> Walked {
        if let Some(w) = reaches
            .walks
            .iter()
            .find(|w| w.depth == depth && w.steps == *steps)
        {
            return w.walked.clone();
        }
        if reaches.rows >= READ_CAP {
            return None;
        }
        let walked = self
            .walk(from, depth, steps, &mut reaches.rows)
            .map(|reached| {
                let mut nodes = from.to_vec();
                nodes.extend(reached.keys());
                nodes.sort_unstable();
                (Rc::from(nodes), Rc::new(reached))
            });
        if self.halted() {
            return None;
        }
        reaches.walks.push(Walk {
            depth,
            steps: steps.clone(),
            walked: walked.clone(),
        });
        walked
    }

    /// The nodes up to `depth` steps back along `steps` from `from`, each
    /// with the node of `from` it was reached from. Each row read is a step
    /// and counts in `rows`; `None` past [`WALK_CAP`] nodes, past
    /// [`READ_CAP`] rows, or once validation halts.
    fn walk(
        &mut self,
        from: &[Id],
        depth: usize,
        steps: &FxHashSet<(Iri, bool)>,
        rows: &mut usize,
    ) -> Option<FxHashMap<Id, Id>> {
        let g = self.g;
        let forward = steps.iter().any(|s| !s.1);
        let backward = steps.iter().any(|s| s.1);
        let mut reached: FxHashMap<Id, Id> = FxHashMap::default();
        let mut frontier: Vec<(Id, Id)> = from.iter().map(|&n| (n, n)).collect();
        let mut add = |n: Id, start: Id, next: &mut Vec<(Id, Id)>| {
            if from.binary_search(&n).is_err() && !reached.contains_key(&n) {
                reached.insert(n, start);
                next.push((n, start));
            }
            reached.len() <= WALK_CAP
        };
        let mut read = |run: &mut Self| {
            #[cfg(test)]
            super::ROWS_WALKED.with(|c| c.set(c.get() + 1));
            *rows += 1;
            run.charge(1);
            *rows <= READ_CAP && !run.halted()
        };
        for _ in 0..depth {
            if frontier.is_empty() {
                break;
            }
            let mut next = Vec::new();
            for &(n, start) in &frontier {
                self.poll(1);
                if self.halted() {
                    return None;
                }
                // A forward step into `n` is a triple with `n` as object.
                if forward {
                    for (_, t) in g.incoming(n) {
                        if !read(self) {
                            return None;
                        }
                        if steps.contains(&(t.p, false)) && !add(t.s, start, &mut next) {
                            return None;
                        }
                    }
                }
                if backward {
                    for (_, t) in g.out(n) {
                        if !read(self) {
                            return None;
                        }
                        if steps.contains(&(t.p, true)) && !add(t.o, start, &mut next) {
                            return None;
                        }
                    }
                }
            }
            frontier = next;
        }
        Some(reached)
    }

    /// Whether shape `s` targets the instances of a class.
    fn class_targets(&mut self, s: &model::Shape) -> bool {
        let target_class = vocab::get().target_class;
        s.targets
            .iter()
            .any(|&t| self.g.triple_at(t).p == target_class)
            || self.is_class(s.node)
    }
}
