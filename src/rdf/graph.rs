//! The graph SHACL validation and SPARQL queries read: the union of several
//! documents' triples, with blank nodes kept apart per document. Every
//! distinct term gets a dense [`Id`]; literals are borrowed from the
//! documents' parses, never copied. Triples are indexed by subject and object
//! (compressed rows) and by predicate.

use crate::syntax::{BlankId, Direction, Iri, Node, Triple};
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

/// A term of the graph, numbered densely from 0.
pub type Id = u32;

/// A triple not from a parse ([`Graph::with_triples`]): subject,
/// predicate, object.
pub(crate) type NodeTriple = (Node, Iri, Node);

/// A literal's lexical form, datatype, language tag and base direction.
pub(crate) type LiteralKey<'a> = (&'a str, Iri, Option<Iri>, Option<Direction>);

/// A graph's own literals, found by value: by the hash of the value, then
/// compared with the term. It borrows nothing (a map keyed by the borrowed
/// text would make [`Graph`] invariant in its lifetime).
#[derive(Default)]
struct LiteralIds {
    by_hash: FxHashMap<u64, Id>,
    /// Literals whose hash another one has already.
    collided: Vec<Id>,
}

fn literal_hash(key: &LiteralKey) -> u64 {
    let mut h = FxHasher::default();
    key.hash(&mut h);
    h.finish()
}

/// What an [`Id`] stands for.
#[derive(Clone, Copy, Debug)]
pub enum Term<'a> {
    Iri(Iri),
    /// A blank node, numbered across the graph.
    Blank(u32),
    /// A literal or a triple term, borrowed from its document's parse.
    Value(&'a Node),
}

impl PartialEq for Term<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Term::Iri(a), Term::Iri(b)) => a == b,
            (Term::Blank(a), Term::Blank(b)) => a == b,
            (Term::Value(a), Term::Value(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Term<'_> {}

impl Hash for Term<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        match self {
            Term::Iri(i) => (0u8, i).hash(h),
            Term::Blank(b) => (1u8, b).hash(h),
            Term::Value(n) => (2u8, n).hash(h),
        }
    }
}

impl<'a> Term<'a> {
    /// The literal's lexical form, datatype and language tag.
    pub fn literal(&self) -> Option<(&'a str, Iri, Option<Iri>)> {
        match self {
            Term::Value(Node::Literal {
                value,
                datatype,
                lang,
                ..
            }) => Some((value, *datatype, *lang)),
            _ => None,
        }
    }

    /// The base direction of a directional language-tagged string.
    pub(crate) fn direction(&self) -> Option<Direction> {
        match self {
            Term::Value(Node::Literal { dir, .. }) => *dir,
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GTriple {
    pub(crate) s: Id,
    pub(crate) p: Iri,
    pub o: Id,
}

/// Triple indexes grouped by one position: dense rows of `items`,
/// `offsets[id]..offsets[id + 1]`, for a graph built whole; a sparse map for an
/// overlay, whose few triples mention terms spread over the whole base.
#[derive(Default)]
struct Rows {
    offsets: Vec<u32>,
    items: Vec<u32>,
    sparse: FxHashMap<Id, Vec<u32>>,
}

impl Rows {
    fn build(n_terms: usize, keys: impl Iterator<Item = Id> + Clone) -> Rows {
        let mut offsets = vec![0u32; n_terms + 1];
        for k in keys.clone() {
            offsets[k as usize + 1] += 1;
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut fill = offsets.clone();
        let mut items = vec![0u32; offsets[n_terms] as usize];
        for (t, k) in keys.enumerate() {
            let slot = &mut fill[k as usize];
            items[*slot as usize] = t as u32;
            *slot += 1;
        }
        Rows {
            offsets,
            items,
            sparse: FxHashMap::default(),
        }
    }

    fn get(&self, id: Id) -> &[u32] {
        if !self.sparse.is_empty()
            && let Some(v) = self.sparse.get(&id)
        {
            return v;
        }
        let i = id as usize;
        match (self.offsets.get(i), self.offsets.get(i + 1)) {
            (Some(&a), Some(&b)) => &self.items[a as usize..b as usize],
            _ => &[],
        }
    }
}

/// The triples one row of an index names: the overlay's, then the base's.
struct Adjacent<'g> {
    own: std::slice::Iter<'g, u32>,
    base: std::slice::Iter<'g, u32>,
    own_triples: &'g [GTriple],
    /// The number of the overlay's first triple.
    own_from: u32,
    base_triples: &'g [GTriple],
}

impl<'g> Iterator for Adjacent<'g> {
    type Item = (u32, &'g GTriple);

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(&i) = self.own.next() {
            return Some((i, &self.own_triples[(i - self.own_from) as usize]));
        }
        let &i = self.base.next()?;
        Some((i, &self.base_triples[i as usize]))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.own.len() + self.base.len();
        (n, Some(n))
    }
}

/// A graph. [`Graph::new`] builds one whole; [`Graph::overlay`] adds one
/// document's triples to a finished graph (the base, shared) without copying
/// or re-indexing it, so many small datasets can each be read together with
/// the same large graph at a cost in proportion to their own size.
///
/// Term and triple numbers continue the base's: an overlay's own start where
/// the base's end. What a lookup yields from the overlay comes before what it
/// yields from the base.
pub struct Graph<'a> {
    /// The finished graph this one adds to; never itself an overlay.
    base: Option<Arc<Graph<'a>>>,
    /// The number of terms and of triples in the base.
    term_off: u32,
    tri_off: u32,
    /// Terms this graph added, numbered from `term_off`.
    terms: Vec<Term<'a>>,
    /// Term -> id, for the terms in `terms`. The `u32` scopes triple terms
    /// that contain blank nodes to their document (u32::MAX otherwise), as
    /// blank nodes themselves are.
    ids: FxHashMap<(Term<'a>, u32), Id>,
    /// Triples this graph added, numbered from `tri_off`.
    triples: Vec<GTriple>,
    /// Per triple added: (document, index into that document's triples).
    origin: Vec<(u32, u32)>,
    by_s: Rows,
    by_o: Rows,
    by_p: FxHashMap<Iri, Vec<u32>>,
    /// Per document (the base's first): the number its blank nodes are offset by.
    blank_base: Vec<u32>,
    /// The number the next document's blank nodes would be offset by.
    blank_end: u32,
    /// Per triple term with blank nodes: the offset of its document, so the
    /// blank nodes inside carry the numbers the same nodes have outside.
    term_base: FxHashMap<Id, u32>,
    /// The literals among `terms`, by value, once one is looked for
    /// ([`Graph::literal`]).
    literals: OnceLock<LiteralIds>,
    /// One bit per triple added, from `tri_off`, set for a repeat
    /// ([`Graph::is_repeat`]); empty when there is none.
    repeats: Vec<u64>,
    /// Whether this graph or its base has a repeat.
    any_repeats: bool,
}

#[cfg(test)]
thread_local! {
    /// Triples this thread has indexed into a graph, to tell what a run costs.
    pub(crate) static INDEXED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Terms this thread has looked at to find literals by value.
    pub(crate) static TERMS_WALKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl<'a> Graph<'a> {
    /// The union of `docs`; a blank node of one document never equals one of
    /// another. Triple terms are compared by content. Triples with an
    /// undeclared prefix ([`Triple::unresolved`]) are left out.
    pub fn new(docs: &[&'a [Triple]]) -> Graph<'a> {
        Graph::with_triples(docs, &[])
    }

    /// [`Graph::new`] with `more` triples that are not from a parse (a
    /// reasoner's): their blank nodes are numbered as the graph numbers
    /// them, so a number below the documents' end is a blank node of a
    /// document and one past it a new node. They are document number
    /// `docs.len()` in [`Graph::origin`].
    pub(crate) fn with_triples(docs: &[&'a [Triple]], more: &'a [NodeTriple]) -> Graph<'a> {
        let total: usize = docs.iter().map(|d| d.len()).sum::<usize>() + more.len();
        let mut g = Graph::empty(None, total, docs.len());
        for triples in docs {
            g.add_document::<false>(triples);
        }
        let rows = more.iter().enumerate().map(|(i, (s, p, o))| (i, s, *p, o));
        let max = g.add_triples::<false>(0, docs.len() as u32, rows);
        g.blank_end = g.blank_end.max(max);
        let n = g.terms.len();
        g.by_s = Rows::build(n, g.triples.iter().map(|t| t.s));
        g.by_o = Rows::build(n, g.triples.iter().map(|t| t.o));
        g.mark_repeats();
        g
    }

    /// `base` with one more document, `triples`, which is document number
    /// `documents()` of `base` in [`Graph::origin`] and the blank nodes.
    /// Its blank nodes are its own. Costs in proportion to `triples`.
    pub(crate) fn overlay(base: &Arc<Graph<'a>>, triples: &'a [Triple]) -> Graph<'a> {
        debug_assert!(base.base.is_none(), "an overlay of an overlay");
        let mut g = Graph::empty(Some(base.clone()), triples.len(), 1);
        g.add_document::<true>(triples);
        g.mark_repeats();
        g
    }

    fn empty(base: Option<Arc<Graph<'a>>>, triples: usize, docs: usize) -> Graph<'a> {
        let (term_off, tri_off, blank_base, blank_end) = match &base {
            Some(b) => (
                b.term_off + b.terms.len() as u32,
                b.tri_off + b.triples.len() as u32,
                b.blank_base.clone(),
                b.blank_end,
            ),
            None => (0, 0, Vec::with_capacity(docs), 0),
        };
        Graph {
            base,
            term_off,
            tri_off,
            terms: Vec::new(),
            ids: FxHashMap::default(),
            triples: Vec::with_capacity(triples),
            origin: Vec::with_capacity(triples),
            by_s: Rows::default(),
            by_o: Rows::default(),
            by_p: FxHashMap::default(),
            blank_base,
            blank_end,
            term_base: FxHashMap::default(),
            literals: OnceLock::new(),
            repeats: Vec::new(),
            any_repeats: false,
        }
    }

    /// `OVERLAY`: the graph has a base (a separate path, so that building a
    /// graph whole does not pay for it).
    fn add_document<const OVERLAY: bool>(&mut self, triples: &'a [Triple]) {
        let base = self.blank_end;
        let d = self.blank_base.len() as u32;
        self.blank_base.push(base);
        let rows = triples
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.unresolved)
            .map(|(i, t)| (i, &t.s, t.p, &t.o));
        let max = self.add_triples::<OVERLAY>(base, d, rows);
        self.blank_end = base.saturating_add(max);
    }

    /// Add `rows` (index, subject, predicate, object) as document `d`, its
    /// blank nodes offset by `base`; one past the highest blank node number.
    fn add_triples<const OVERLAY: bool>(
        &mut self,
        base: u32,
        d: u32,
        rows: impl Iterator<Item = (usize, &'a Node, Iri, &'a Node)>,
    ) -> u32 {
        let mut max = 0u32;
        for (i, s, p, o) in rows {
            let s = self.add::<OVERLAY>(base, s, &mut max);
            let o = self.add::<OVERLAY>(base, o, &mut max);
            let at = self.tri_off + self.triples.len() as u32;
            self.by_p.entry(p).or_default().push(at);
            if OVERLAY {
                self.by_s.sparse.entry(s).or_default().push(at);
                self.by_o.sparse.entry(o).or_default().push(at);
            }
            self.triples.push(GTriple { s, p, o });
            self.origin.push((d, i as u32));
            #[cfg(test)]
            INDEXED.with(|c| c.set(c.get() + 1));
        }
        max
    }

    fn add<const OVERLAY: bool>(&mut self, base: u32, n: &'a Node, max: &mut u32) -> Id {
        let term = match n {
            Node::Iri(i) => Term::Iri(*i),
            Node::Blank(BlankId(b)) => {
                *max = (*max).max(b.saturating_add(1));
                Term::Blank(base.saturating_add(*b))
            }
            Node::Literal { .. } | Node::Triple(_) => Term::Value(n),
        };
        let scope = if matches!(n, Node::Triple(_)) && first_blank(n).is_some() {
            // Count the blank nodes inside, so the next document's start after them.
            let mut b = 0;
            blank_max(n, &mut b);
            *max = (*max).max(b);
            base
        } else {
            u32::MAX
        };
        let id = self.intern::<OVERLAY>(term, scope);
        if scope != u32::MAX {
            self.term_base.entry(id).or_insert(base);
        }
        id
    }

    fn intern<const OVERLAY: bool>(&mut self, t: Term<'a>, scope: u32) -> Id {
        if OVERLAY && let Some(&id) = self.base.as_ref().and_then(|b| b.ids.get(&(t, scope))) {
            return id;
        }
        if let Some(&id) = self.ids.get(&(t, scope)) {
            return id;
        }
        let id = self.term_off + self.terms.len() as Id;
        self.terms.push(t);
        self.ids.insert((t, scope), id);
        id
    }

    pub fn term(&self, id: Id) -> Term<'a> {
        match id.checked_sub(self.term_off) {
            Some(i) => self.terms[i as usize],
            None => self.base.as_ref().expect("a base term").terms[id as usize],
        }
    }

    /// The number of triples.
    pub(crate) fn len(&self) -> usize {
        self.tri_off as usize + self.triples.len()
    }

    /// The number of documents (of the base and the overlay).
    #[cfg(test)]
    pub(crate) fn documents(&self) -> u32 {
        self.blank_base.len() as u32
    }

    /// The id of the literal `key`, if the graph has it. The first look
    /// walks the terms this graph added, once: an overlay walks its own, and
    /// the shared base walks its terms once for all its overlays.
    pub(crate) fn literal(&self, key: &LiteralKey) -> Option<Id> {
        self.own_literal(key)
            .or_else(|| self.base.as_ref()?.own_literal(key))
    }

    fn own_literal(&self, key: &LiteralKey) -> Option<Id> {
        let ids = self.literals.get_or_init(|| {
            let mut ids = LiteralIds::default();
            for (i, t) in self.terms.iter().enumerate() {
                #[cfg(test)]
                TERMS_WALKED.with(|c| c.set(c.get() + 1));
                let Some((v, d, l)) = t.literal() else {
                    continue;
                };
                let id = self.term_off + i as Id;
                // Terms are distinct: a hash already taken is a collision.
                match ids.by_hash.entry(literal_hash(&(v, d, l, t.direction()))) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(id);
                    }
                    std::collections::hash_map::Entry::Occupied(_) => ids.collided.push(id),
                }
            }
            ids
        });
        let is = |id: &Id| {
            let t = self.term(*id);
            t.literal()
                .is_some_and(|(v, d, l)| (v, d, l, t.direction()) == *key)
        };
        ids.by_hash
            .get(&literal_hash(key))
            .filter(|id| is(id))
            .or_else(|| ids.collided.iter().find(|id| is(id)))
            .copied()
    }

    /// Every term with its id, the overlay's first.
    #[cfg(test)]
    pub(crate) fn terms(&self) -> impl Iterator<Item = (Id, Term<'a>)> + '_ {
        let base: &[Term<'a>] = self.base.as_deref().map_or(&[], |b| &b.terms);
        self.terms
            .iter()
            .enumerate()
            .map(|(i, t)| (self.term_off + i as Id, *t))
            .chain(base.iter().enumerate().map(|(i, t)| (i as Id, *t)))
    }

    /// Triple number `t`.
    pub(crate) fn triple_at(&self, t: u32) -> &GTriple {
        match t.checked_sub(self.tri_off) {
            Some(i) => &self.triples[i as usize],
            None => &self.base.as_ref().expect("a base triple").triples[t as usize],
        }
    }

    /// The (document, index into that document's triples) of triple `t`.
    pub(crate) fn origin(&self, t: u32) -> (u32, u32) {
        match t.checked_sub(self.tri_off) {
            Some(i) => self.origin[i as usize],
            None => self.base.as_ref().expect("a base triple").origin[t as usize],
        }
    }

    /// Whether triple `t` equals a triple before it: in a graph built whole,
    /// one with a lower number; in an overlay, any of the base's or one of
    /// its own with a lower number. The graph keeps a triple once per
    /// document that has it, and once each time a document has it; a graph
    /// read as a set keeps the triples that are not repeats. A graph marks
    /// its repeats when it is built: a whole one once, for all its
    /// overlays; an overlay at a cost in proportion to its own triples.
    pub(crate) fn is_repeat(&self, t: u32) -> bool {
        match t.checked_sub(self.tri_off) {
            Some(i) => {
                let i = i as usize;
                self.repeats
                    .get(i / 64)
                    .is_some_and(|w| w >> (i % 64) & 1 == 1)
            }
            None => self.base.as_ref().expect("a base triple").is_repeat(t),
        }
    }

    /// Whether any triple is a repeat ([`Graph::is_repeat`]): when none is,
    /// a reader skips the test per triple.
    pub(crate) fn has_repeats(&self) -> bool {
        self.any_repeats
    }

    /// Marks the repeats among the triples this graph added.
    fn mark_repeats(&mut self) {
        let mut marks = Vec::new();
        match self.base.as_deref() {
            // Copies share a subject: a subject's row at a time, in triple
            // order, so the set holds one row, not the whole graph.
            None => {
                let mut seen = FxHashSet::default();
                let rows = &self.by_s;
                for w in rows.offsets.windows(2) {
                    let row = &rows.items[w[0] as usize..w[1] as usize];
                    if row.len() < 2 {
                        continue;
                    }
                    clear_small(&mut seen);
                    for &t in row {
                        let x = &self.triples[t as usize];
                        if !seen.insert((x.p, x.o)) {
                            marks.push(t as usize);
                        }
                    }
                }
            }
            // An overlay's own triples, one subject at a time (as above):
            // repeats of an earlier overlay triple stop at `seen` before
            // looking at the base; a short base row (subject or object) is
            // scanned, and a long base subject row is hashed at most once.
            Some(b) => {
                const SCAN: usize = 32;
                let mut seen = FxHashSet::default();
                for (&s, own) in &self.by_s.sparse {
                    let base_s = b.by_s.get(s);
                    if base_s.is_empty() && own.len() < 2 {
                        continue;
                    }
                    if own.len() >= 2 {
                        clear_small(&mut seen);
                    }
                    let mut base_row: Option<FxHashSet<(Iri, Id)>> = None;
                    for &at in own {
                        let i = (at - self.tri_off) as usize;
                        let t = &self.triples[i];
                        if own.len() >= 2 && !seen.insert((t.p, t.o)) {
                            marks.push(i);
                            continue;
                        }
                        if base_s.is_empty() {
                            continue;
                        }
                        let in_base = if let Some(set) = &base_row {
                            set.contains(&(t.p, t.o))
                        } else {
                            let base_o = b.by_o.get(t.o);
                            let row = if base_s.len() <= base_o.len() {
                                base_s
                            } else {
                                base_o
                            };
                            if row.len() <= SCAN || own.len() == 1 {
                                row.iter().any(|&j| {
                                    let u = &b.triples[j as usize];
                                    (u.s, u.p, u.o) == (t.s, t.p, t.o)
                                })
                            } else {
                                let set = base_row.insert(
                                    base_s
                                        .iter()
                                        .map(|&j| {
                                            let u = &b.triples[j as usize];
                                            (u.p, u.o)
                                        })
                                        .collect(),
                                );
                                set.contains(&(t.p, t.o))
                            }
                        };
                        if in_base {
                            marks.push(i);
                        }
                    }
                }
            }
        }
        if !marks.is_empty() {
            self.repeats = vec![0u64; self.triples.len().div_ceil(64)];
            for i in marks {
                self.repeats[i / 64] |= 1 << (i % 64);
            }
        }
        self.any_repeats =
            !self.repeats.is_empty() || self.base.as_ref().is_some_and(|b| b.any_repeats);
    }

    /// Every triple with its number, the overlay's first.
    pub(crate) fn numbered(&self) -> impl Iterator<Item = (u32, &GTriple)> {
        self.added().chain(self.base.iter().flat_map(|b| b.added()))
    }

    /// The triples the overlay added (all of a graph built whole), with their
    /// numbers.
    pub(crate) fn added(&self) -> impl Iterator<Item = (u32, &GTriple)> {
        self.triples
            .iter()
            .enumerate()
            .map(|(i, t)| (self.tri_off + i as u32, t))
    }

    pub(crate) fn id(&self, t: Term<'a>) -> Option<Id> {
        // Lookups by content: triple terms with blank nodes are per document.
        self.find(t, u32::MAX)
    }

    /// The id of `t` scoped by `scope` (as `ids` keys it), the overlay's or
    /// the base's. `t` may borrow for less than the graph.
    fn find(&self, t: Term<'_>, scope: u32) -> Option<Id> {
        fn get<'g>(g: &Graph<'g>, key: &(Term<'g>, u32)) -> Option<Id> {
            g.ids
                .get(key)
                .or_else(|| g.base.as_ref()?.ids.get(key))
                .copied()
        }
        get(self, &(t, scope))
    }

    /// The id of triple term `n`, found by content. The blank nodes in `n`
    /// carry their numbers in the graph ([`Term::Blank`]), as
    /// [`Graph::term_blank_base`] gives them.
    pub(crate) fn triple_term(&self, n: &Node) -> Option<Id> {
        let Some(b) = first_blank(n) else {
            return self.find(Term::Value(n), u32::MAX);
        };
        // The graph keeps a document's triple term with the document's own
        // numbers, scoped by the number they are offset by.
        let (_, local) = self.blank_origin(b);
        let base = b - local;
        self.find(Term::Value(&unshift(n, base)?), base)
    }

    pub(crate) fn iri(&self, i: Iri) -> Option<Id> {
        self.id(Term::Iri(i))
    }

    /// The term for node `n` of document `doc`, if the graph has it.
    pub(crate) fn node(&self, doc: u32, n: &'a Node) -> Option<Id> {
        match n {
            Node::Iri(i) => self.iri(*i),
            Node::Blank(BlankId(b)) => {
                let base = *self.blank_base.get(doc as usize)?;
                self.id(Term::Blank(base.saturating_add(*b)))
            }
            _ => self.id(Term::Value(n)),
        }
    }

    /// The number added to the blank nodes inside triple term `id` to get
    /// their numbers in the graph (0 for a term without blank nodes).
    pub(crate) fn term_blank_base(&self, id: Id) -> u32 {
        self.term_base
            .get(&id)
            .or_else(|| self.base.as_ref()?.term_base.get(&id))
            .copied()
            .unwrap_or(0)
    }

    /// The (document, number in that document) of blank node `Term::Blank(b)`.
    pub(crate) fn blank_origin(&self, b: u32) -> (u32, u32) {
        // A document without blank nodes shares its base with the next one.
        let d = self.blank_base.partition_point(|&base| base <= b).max(1) - 1;
        (d as u32, b - self.blank_base.get(d).copied().unwrap_or(0))
    }

    pub fn as_iri(&self, id: Id) -> Option<Iri> {
        match self.term(id) {
            Term::Iri(i) => Some(i),
            _ => None,
        }
    }

    /// The triples in `own` (the overlay's rows) and `base` (the base's),
    /// the overlay's first, each with its number.
    fn adjacent<'g>(&'g self, own: &'g [u32], base: &'g [u32]) -> Adjacent<'g> {
        Adjacent {
            own: own.iter(),
            base: base.iter(),
            own_triples: &self.triples,
            own_from: self.tri_off,
            base_triples: self.base.as_deref().map_or(&[], |b| &b.triples),
        }
    }

    /// Triples with subject `s`.
    pub(crate) fn out(&self, s: Id) -> impl Iterator<Item = (u32, &GTriple)> {
        let base = self.base.as_deref().map_or(&[][..], |b| b.by_s.get(s));
        self.adjacent(self.by_s.get(s), base)
    }

    /// Triples with object `o`.
    pub(crate) fn incoming(&self, o: Id) -> impl Iterator<Item = (u32, &GTriple)> {
        let base = self.base.as_deref().map_or(&[][..], |b| b.by_o.get(o));
        self.adjacent(self.by_o.get(o), base)
    }

    /// Triples with predicate `p`.
    pub fn with_p(&self, p: Iri) -> impl Iterator<Item = &GTriple> {
        self.numbered_with_p(p).map(|t| t.1)
    }

    /// Triples with predicate `p`, with their numbers.
    pub(crate) fn numbered_with_p(&self, p: Iri) -> impl Iterator<Item = (u32, &GTriple)> {
        let own = self.by_p.get(&p).map_or(&[][..], Vec::as_slice);
        let base = self
            .base
            .as_ref()
            .and_then(|b| b.by_p.get(&p))
            .map_or(&[][..], Vec::as_slice);
        self.adjacent(own, base)
    }

    /// The objects of `s` and `p`, each once (a triple two documents have
    /// is one triple).
    pub fn objects(&self, s: Id, p: Iri) -> impl Iterator<Item = Id> {
        let any = self.has_repeats();
        self.out(s)
            .filter(move |t| t.1.p == p && !(any && self.is_repeat(t.0)))
            .map(|t| t.1.o)
    }

    /// The subjects of `p` and `o`, each once.
    pub(crate) fn subjects(&self, p: Iri, o: Id) -> impl Iterator<Item = Id> {
        let any = self.has_repeats();
        self.incoming(o)
            .filter(move |t| t.1.p == p && !(any && self.is_repeat(t.0)))
            .map(|t| t.1.s)
    }

    pub fn object(&self, s: Id, p: Iri) -> Option<Id> {
        self.objects(s, p).next()
    }

    /// The members of the RDF collection starting at `head`, in order
    /// (cycle-safe; stops at the first malformed cell).
    pub fn list(&self, head: Id) -> Vec<Id> {
        let v = list_vocab();
        let mut out = Vec::new();
        let mut cur = head;
        let mut seen = rustc_hash::FxHashSet::default();
        while self.as_iri(cur) != Some(v.rdf_nil) && seen.insert(cur) {
            let (Some(first), Some(rest)) =
                (self.object(cur, v.rdf_first), self.object(cur, v.rdf_rest))
            else {
                if let Some(first) = self.object(cur, v.rdf_first) {
                    out.push(first);
                }
                break;
            };
            out.push(first);
            cur = rest;
        }
        out
    }
}

/// Empties `set` for reuse, and drops its storage past 256 entries: clearing
/// costs in proportion to the capacity, so one large use would make each
/// later small one pay for it again.
pub(crate) fn clear_small<T>(set: &mut FxHashSet<T>) {
    if set.capacity() > 256 {
        *set = FxHashSet::default();
    } else {
        set.clear();
    }
}

/// The number of the first blank node in `n`, inside a triple term too.
fn first_blank(n: &Node) -> Option<u32> {
    match n {
        Node::Triple(t) => first_blank(&t.0).or_else(|| first_blank(&t.2)),
        Node::Blank(BlankId(b)) => Some(*b),
        _ => None,
    }
}

/// `n` with `base` taken from the number of each blank node inside; `None`
/// when one is below it.
fn unshift(n: &Node, base: u32) -> Option<Node> {
    Some(match n {
        Node::Triple(t) => {
            Node::Triple(Box::new((unshift(&t.0, base)?, t.1, unshift(&t.2, base)?)))
        }
        Node::Blank(BlankId(b)) => Node::Blank(BlankId(b.checked_sub(base)?)),
        _ => n.clone(),
    })
}

/// Raise `max` to one past the number of each blank node in `n`, inside a
/// triple term too: a document's blank nodes are numbered below its
/// maximum, and the next document's start there.
pub(crate) fn blank_max(n: &Node, max: &mut u32) {
    match n {
        Node::Triple(t) => {
            blank_max(&t.0, max);
            blank_max(&t.2, max);
        }
        Node::Blank(BlankId(b)) => *max = (*max).max(b.saturating_add(1)),
        _ => {}
    }
}

/// `rdf:first`, `rdf:rest` and `rdf:nil`, interned once.
struct ListVocab {
    rdf_first: Iri,
    rdf_rest: Iri,
    rdf_nil: Iri,
}

fn list_vocab() -> &'static ListVocab {
    static V: std::sync::OnceLock<ListVocab> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        let rdf = |l: &str| Iri::intern(&format!("{}{l}", crate::syntax::RDF));
        ListVocab {
            rdf_first: rdf("first"),
            rdf_rest: rdf("rest"),
            rdf_nil: rdf("nil"),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{Direction, PrefixMap, Syntax, parse};

    /// The triples not repeats are the distinct ones, whole or as an
    /// overlay: a triple of the base that the overlay has too, one the
    /// overlay has two times, and one two documents of the base have.
    #[test]
    fn the_triples_not_repeats_are_each_triple_once() {
        let doc = |t: &str| parse(t, &PrefixMap::default(), Syntax::Turtle);
        let a = doc("<http://e/s> <http://e/p> <http://e/o> .\n_:b <http://e/p> <http://e/o> .");
        let b = doc("<http://e/s> <http://e/p> <http://e/o> .\n<http://e/s> <http://e/q> 1 .");
        let c = doc(
            "<http://e/s> <http://e/q> 1 .\n<http://e/t> <http://e/p> <http://e/o> .\n<http://e/t> <http://e/p> <http://e/o> .\n_:b <http://e/p> <http://e/o> .",
        );
        let kept = |g: &Graph| g.numbered().filter(|t| !g.is_repeat(t.0)).count();
        // s p o, _:b(a) p o, s q 1.
        assert_eq!(kept(&Graph::new(&[&a.triples, &b.triples])), 3);
        // ... and t p o, _:b(c) p o.
        let whole = Graph::new(&[&a.triples, &b.triples, &c.triples]);
        assert_eq!(kept(&whole), 5);
        let base = Arc::new(Graph::new(&[&a.triples, &b.triples]));
        let over = Graph::overlay(&base, &c.triples);
        assert_eq!(kept(&over), 5);
        assert_eq!(kept(&base), 3, "the base's own repeats");
        // The later copy is the repeat: b's `s p o` (2), c's `s q 1` (4) and
        // c's second `t p o` (6), whole or as an overlay.
        let marked = |g: &Graph| {
            let mut m: Vec<u32> = g
                .numbered()
                .map(|t| t.0)
                .filter(|&n| g.is_repeat(n))
                .collect();
            m.sort_unstable();
            m
        };
        assert_eq!(marked(&whole), [2, 4, 6]);
        assert_eq!(marked(&over), [2, 4, 6]);
        assert!(whole.has_repeats() && over.has_repeats());
        assert!(!Graph::new(&[&a.triples]).has_repeats());
    }

    /// An overlay with thousands of triples on a hub subject and a shared
    /// object, over a base with thousands of triples on the same hub and
    /// object, marks repeats of the base and of its own earlier triples
    /// without scanning the long base row per triple.
    #[test]
    fn an_overlay_on_a_long_base_row_marks_repeats() {
        const N: usize = 5_000;
        let hub = |prefix: &str, extra: &str| {
            let mut text = String::from("@prefix ex: <http://e/> .\n");
            for i in 0..N {
                text.push_str(&format!("ex:hub ex:{prefix}{i} true .\n"));
            }
            text.push_str(extra);
            parse(&text, &PrefixMap::default(), Syntax::Turtle)
        };
        let a = hub("p", "");
        let extra = format!(
            "ex:hub ex:p0 true .\nex:hub ex:p0 true .\nex:hub ex:q0 true .\nex:hub ex:p{} true .\n",
            N - 1
        );
        let b = hub("q", &extra);
        let base = Arc::new(Graph::new(&[&a.triples]));
        let over = Graph::overlay(&base, &b.triples);
        assert!(!base.has_repeats());
        assert!(over.has_repeats());
        let mut marked: Vec<u32> = over
            .numbered()
            .map(|t| t.0)
            .filter(|&n| over.is_repeat(n))
            .collect();
        marked.sort_unstable();
        let n = N as u32;
        assert_eq!(marked, [2 * n, 2 * n + 1, 2 * n + 2, 2 * n + 3]);
        let kept = over.numbered().filter(|t| !over.is_repeat(t.0)).count();
        assert_eq!(kept, 2 * N);
    }

    #[test]
    fn blank_nodes_stay_apart_per_document() {
        let a = parse(
            "_:b <http://e/p> \"x\" .",
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        let b = parse(
            "_:b <http://e/p> \"x\" .",
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        let g = Graph::new(&[&a.triples, &b.triples]);
        assert_eq!(g.len(), 2);
        assert_ne!(g.triples[0].s, g.triples[1].s);
        // Equal literals are one term.
        assert_eq!(g.triples[0].o, g.triples[1].o);
        assert_eq!(g.out(g.triples[1].s).count(), 1);
        assert_eq!(g.incoming(g.triples[0].o).count(), 2);
    }

    #[test]
    fn lists() {
        let p = parse(
            "<http://e/s> <http://e/p> ( 1 2 3 ) .",
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        let g = Graph::new(&[&p.triples]);
        let head = g.object(
            g.iri(Iri::intern("http://e/s")).unwrap(),
            Iri::intern("http://e/p"),
        );
        assert_eq!(g.list(head.unwrap()).len(), 3);
    }

    #[test]
    fn triples_with_an_undeclared_prefix_stay_out_of_the_graph() {
        let p = parse(
            "<http://e/a> <http://e/p> nope:o , <http://e/o> .\nnope:s <http://e/p> <http://e/o> .\n<http://e/b> <http://e/p> <http://e/o> .",
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert_eq!(p.triples.len(), 4);
        let g = Graph::new(&[&p.triples]);
        assert_eq!(g.len(), 2);
        // `origin` still names the triple's place in the document.
        assert_eq!(g.origin, [(0, 1), (0, 3)]);
        // An absolute IRI spelled like an undeclared name stays in.
        let p = parse(
            "urn:isbn:1 <http://e/p> 2 .\n<urn:isbn:1> <http://e/p> 1 .\n",
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert_eq!(Graph::new(&[&p.triples]).len(), 1);
    }

    #[test]
    fn a_literal_has_a_direction_apart_from_its_tag() {
        let p = parse(
            "<http://e/a> <http://e/p> \"x\"@ar--rtl , \"x\"@ar--ltr , \"x\"@ar .",
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        let g = Graph::new(&[&p.triples]);
        // Three literals: the tag alone does not tell them apart.
        let objects: Vec<_> = g.triples.iter().map(|t| g.term(t.o)).collect();
        assert_eq!(g.terms().count(), 4);
        let dirs: Vec<_> = objects
            .iter()
            .map(|t| (t.literal().unwrap().2.map(|l| l.to_string()), t.direction()))
            .collect();
        let ar = Some("ar".to_string());
        assert_eq!(
            dirs,
            [
                (ar.clone(), Some(Direction::Rtl)),
                (ar.clone(), Some(Direction::Ltr)),
                (ar, None)
            ]
        );
    }

    /// A term as text, with blank nodes named by their document.
    fn show(g: &Graph, id: Id) -> String {
        match g.term(id) {
            Term::Iri(i) => i.to_string(),
            Term::Blank(b) => {
                let (d, n) = g.blank_origin(b);
                format!("_:{d}.{n}")
            }
            Term::Value(n) => format!("{n:?}"),
        }
    }

    fn shown(g: &Graph, t: &GTriple) -> String {
        format!("{} {} {}", show(g, t.s), t.p, show(g, t.o))
    }

    /// Reading an overlay is reading the graph of all its documents built
    /// whole, with blank nodes still apart per document; the overlay's own
    /// triples come first.
    #[test]
    fn an_overlay_reads_as_the_union_of_its_documents() {
        let parse = |t: &str| parse(t, &PrefixMap::default(), Syntax::Turtle);
        let a = parse("<http://e/a> <http://e/p> _:b , \"x\" .\n_:b <http://e/q> ( 1 2 ) .");
        let b = parse(
            "<http://e/a> <http://e/p> _:b , \"y\" .\n_:b <http://e/q> \"x\" .\n<http://e/c> <http://e/r> <http://e/a> .",
        );
        let c = parse(
            "_:b <http://e/q> <http://e/c> , \"x\" .\n<http://e/a> <http://e/p> \"y\" , _:b .\nnope:s <http://e/p> \"x\" .",
        );
        let base = Arc::new(Graph::new(&[&a.triples, &b.triples]));
        let base_len = base.len();
        let over = Graph::overlay(&base, &c.triples);
        let whole = Graph::new(&[&a.triples, &b.triples, &c.triples]);
        assert_eq!(over.len(), whole.len());
        assert_eq!(over.documents(), 3);
        assert_eq!(base.len(), base_len, "the base is not changed");
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        let all = |g: &Graph| sorted(g.numbered().map(|t| shown(g, t.1)).collect());
        assert_eq!(all(&over), all(&whole));
        assert_eq!(over.numbered().count(), over.len());
        for (n, t) in over.numbered() {
            let at = over.triple_at(n);
            assert!((at.s, at.p, at.o) == (t.s, t.p, t.o), "triple {n}");
        }
        // By subject, object and predicate.
        for (id, _) in whole.terms() {
            let name = show(&whole, id);
            let find =
                |g: &Graph| -> Option<Id> { g.terms().map(|t| t.0).find(|&i| show(g, i) == name) };
            let o = find(&over).unwrap_or_else(|| panic!("{name} is in the overlay"));
            let out = |g: &Graph, id| sorted(g.out(id).map(|t| shown(g, t.1)).collect());
            let inc = |g: &Graph, id| sorted(g.incoming(id).map(|t| shown(g, t.1)).collect());
            assert_eq!(out(&over, o), out(&whole, id), "out of {name}");
            assert_eq!(inc(&over, o), inc(&whole, id), "incoming of {name}");
        }
        let p = Iri::intern("http://e/p");
        let with_p = |g: &Graph| sorted(g.with_p(p).map(|t| shown(g, t)).collect());
        assert_eq!(with_p(&over), with_p(&whole));
        // Triple numbers lead to the same triple and place in a document.
        for (t, gt) in over.added() {
            assert_eq!(over.origin(t).0, 2);
            assert_eq!(shown(&over, over.triple_at(t)), shown(&over, gt));
        }
        for t in 0..over.len() as u32 {
            let (d, i) = over.origin(t);
            let doc = [&a, &b, &c][d as usize];
            assert_eq!(doc.triples[i as usize].p, over.triple_at(t).p);
        }
        // The overlay's triples come first.
        let first = over
            .out(over.iri(Iri::intern("http://e/a")).unwrap())
            .next()
            .unwrap()
            .0;
        assert_eq!(over.origin(first).0, 2);
        // Blank nodes of the three documents are three nodes.
        let blanks = over
            .terms()
            .filter(|t| matches!(t.1, Term::Blank(_)))
            .count();
        assert_eq!(
            blanks,
            whole
                .terms()
                .filter(|t| matches!(t.1, Term::Blank(_)))
                .count()
        );
        // Nodes resolve by document, the overlay's included.
        let nb = &c.triples[0].s;
        let id = over.node(2, nb).unwrap();
        assert_eq!(
            over.blank_origin(match over.term(id) {
                Term::Blank(b) => b,
                _ => unreachable!(),
            })
            .0,
            2
        );
        // An undeclared prefix stays out here as well.
        assert!(over.numbered().all(|t| !shown(&over, t.1).contains("nope")));
    }

    /// A6-5: one subject with many triples, then many subjects with two
    /// each. Marking the small rows' repeats must not pay for the large
    /// row's set again on each one: it takes about as long as with the large
    /// row last.
    #[test]
    fn timing_small_rows_after_a_large_one_mark_repeats_quickly() {
        let hub: String = (0..200_000)
            .map(|i| format!("ex:hub ex:p ex:o{i} .\n"))
            .collect();
        let small: String = (0..100_000)
            .map(|i| format!("ex:s{i} ex:p ex:a , ex:b .\n"))
            .collect();
        let build = |body: String| {
            let text = format!("@prefix ex: <http://e/> .\n{body}");
            let p = parse(&text, &PrefixMap::default(), Syntax::Turtle);
            (0..3)
                .map(|_| {
                    let start = std::time::Instant::now();
                    let g = Graph::new(&[&p.triples]);
                    let took = start.elapsed();
                    assert_eq!(g.len(), 400_000);
                    assert!(!g.has_repeats());
                    took
                })
                .min()
                .unwrap()
        };
        let first = build(format!("{hub}{small}"));
        let last = build(format!("{small}{hub}"));
        // About 12 ms either way here; 210 ms first when each small row
        // cleared the large set.
        assert!(
            first < last * 3 + std::time::Duration::from_millis(10),
            "large row first {first:?}, last {last:?}"
        );
    }
}
