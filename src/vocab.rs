//! Well-known RDF vocabularies, embedded at build time (data/vocab.tsv,
//! written by `tools/check-vocab.sh --write`, through tools/build-vocab.mjs,
//! from the sources data/vocab-sources.tsv pins and the corrections in
//! data/vocab-patches.tsv). Vocabularies are
//! looked up by namespace IRI, never by prefix name, so `sd:` bound to your own
//! namespace is never checked against SPARQL Service Description. A
//! vocabulary's other spellings of its namespace (`https://schema.org/`) are
//! the further fields of its `@ns` line.

use crate::syntax::RDF;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::{LazyLock, OnceLock};

static DATA: &str = include_str!("../data/vocab.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TermKind {
    Class,
    Property,
    Individual,
}

#[derive(Debug)]
pub(crate) struct Term {
    pub(crate) local: String,
    pub(crate) kind: TermKind,
    /// A class that is a datatype (typed `rdfs:Datatype`): kind `D` in the
    /// list.
    pub(crate) datatype: bool,
    pub(crate) deprecated: bool,
    pub(crate) label: String,
    pub(crate) comment: String,
    /// Direct super terms (rdfs:subClassOf / rdfs:subPropertyOf), as full IRIs.
    pub(crate) supers: Box<[String]>,
    /// rdfs:domain (schema:domainIncludes for schema.org), as full IRIs.
    pub(crate) domain: Box<[String]>,
    /// rdfs:range (schema:rangeIncludes for schema.org), as full IRIs.
    pub(crate) range: Box<[String]>,
}

pub(crate) struct Vocabulary {
    pub(crate) prefix: &'static str,
    pub(crate) namespace: &'static str,
    body: &'static str,
    terms: OnceLock<Vec<Term>>,
    index: OnceLock<FxHashMap<String, usize>>,
    /// Lowercase local names, parallel to `terms`.
    names: OnceLock<NameTable>,
}

impl Vocabulary {
    pub(crate) fn terms(&self) -> &[Term] {
        self.terms.get_or_init(|| {
            self.body
                .lines()
                .filter_map(|l| parse_term(l, self.namespace))
                .collect()
        })
    }

    /// The term named `local`. In `rdf`, also a container membership
    /// property (`_1`, `_2`, ...), which no list can hold: see [`MEMBERSHIP`].
    pub(crate) fn term(&self, local: &str) -> Option<&Term> {
        let index = self.index.get_or_init(|| {
            self.terms()
                .iter()
                .enumerate()
                .map(|(i, t)| (t.local.clone(), i))
                .collect()
        });
        index
            .get(local)
            .map(|i| &self.terms()[*i])
            .or_else(|| (self.namespace == RDF && is_membership(local)).then(|| &*MEMBERSHIP))
    }

    /// Closest defined term by edit distance, for "did you mean" fixes.
    /// Ties go to the shorter name, then to the earlier term.
    pub(crate) fn suggest(&self, local: &str) -> Option<&Term> {
        let max = (local.chars().count() / 3).clamp(1, 3);
        let table = self
            .names
            .get_or_init(|| NameTable::new(self.terms().iter().map(|t| t.local.as_str())));
        let terms = self.terms();
        let mut best: Option<(usize, usize, usize)> = None;
        table.search(local, max, &mut EditBuf::default(), |i, d| {
            let key = (d, terms[i].local.len(), i);
            if best.is_none_or(|b| key < b) {
                best = Some(key);
            }
        });
        best.map(|(_, _, i)| &terms[i])
    }
}

pub(crate) struct Vocabularies {
    pub(crate) all: Vec<Vocabulary>,
    by_prefix: FxHashMap<&'static str, usize>,
    by_namespace: FxHashMap<&'static str, usize>,
}

pub(crate) static VOCABS: LazyLock<Vocabularies> = LazyLock::new(load);

impl Vocabularies {
    pub(crate) fn by_prefix(&self, prefix: &str) -> Option<&Vocabulary> {
        self.by_prefix.get(prefix).map(|i| &self.all[*i])
    }

    pub(crate) fn by_namespace(&self, ns: &str) -> Option<&Vocabulary> {
        self.by_namespace.get(ns).map(|i| &self.all[*i])
    }

    /// Split an IRI into (vocabulary, local name) if it falls in a known
    /// namespace (the longest one, see [`split_namespace`]).
    pub(crate) fn lookup<'a>(&self, iri: &'a str) -> Option<(&Vocabulary, &'a str)> {
        self.split(iri).map(|(v, _, local)| (v, local))
    }

    /// [`Vocabularies::lookup`], with the namespace as `iri` has it: the
    /// vocabulary's, or another spelling of it (`https://schema.org/` for
    /// schema.org's `http://schema.org/`). To write a name for `iri`,
    /// declare this one: it and the local name are `iri`.
    pub(crate) fn split<'a>(&self, iri: &'a str) -> Option<(&Vocabulary, &'a str, &'a str)> {
        let (ns, local) = split_namespace(iri);
        self.by_namespace(ns).map(|v| (v, ns, local))
    }
}

/// `rdf:_1`, `rdf:_2` and every other container membership property, one
/// term for all of them, answered by [`Vocabulary::term`] and absent from
/// [`Vocabulary::terms`], so completion and "did you mean" do not offer it.
/// Its `local` is `_n`.
static MEMBERSHIP: LazyLock<Term> = LazyLock::new(|| Term {
    local: "_n".to_string(),
    kind: TermKind::Property,
    datatype: false,
    deprecated: false,
    label: String::new(),
    comment: "A container membership property: rdf:_1, rdf:_2 and so on are each a \
              subproperty of rdfs:member (RDF Schema 1.1, 5.1.6)."
        .to_string(),
    supers: Box::new(["http://www.w3.org/2000/01/rdf-schema#member".to_string()]),
    domain: Box::new([]),
    range: Box::new([]),
});

/// `_` and a positive integer without a leading zero: `_1`, `_12`, not
/// `_0`, `_01` or `_x`.
fn is_membership(local: &str) -> bool {
    local.strip_prefix('_').is_some_and(|n| {
        n.starts_with(|c: char| matches!(c, '1'..='9')) && n.bytes().all(|b| b.is_ascii_digit())
    })
}

/// How many delimiters, counted from the right, [`split_namespace`] tries.
const SPLIT_TRIES: usize = 4;

/// Split an IRI into (namespace, local name). The namespace is the longest
/// registered vocabulary namespace that ends in `#`, `/` or `:` and starts
/// the IRI, where the local name may hold colons but no `#` or `/`, and does
/// not end in one: Open Graph's `og:audio:album` is `http://ogp.me/ns#audio:album`,
/// but `http://purl.org/dc/terms/language:` and `https://schema.org/docs/collab/X`
/// are not terms of their vocabularies. Else everything up to the last
/// delimiter. Both parts are empty and whole when the IRI has no delimiter.
pub(crate) fn split_namespace(iri: &str) -> (&str, &str) {
    let mut end = iri.len();
    let mut last = None;
    for _ in 0..SPLIT_TRIES {
        let Some(i) = iri[..end].rfind(['#', '/', ':']) else {
            break;
        };
        let (ns, local) = iri.split_at(i + 1);
        // The first try is the last delimiter, whatever follows it.
        if (last.is_none() || !local.ends_with(':')) && VOCABS.by_namespace(ns).is_some() {
            return (ns, local);
        }
        last.get_or_insert(i + 1);
        // Further left, a `#` or `/` would be inside the local name.
        if iri.as_bytes()[i] != b':' {
            break;
        }
        end = i;
    }
    match last {
        Some(cut) => iri.split_at(cut),
        None => ("", iri),
    }
}

fn load() -> Vocabularies {
    let mut all: Vec<Vocabulary> = Vec::new();
    // (alias, index in `all`): the fields of an `@ns` line after the
    // namespace, other spellings of it.
    let mut aliases = Vec::new();
    // Where the last vocabulary's terms start in DATA.
    let mut body_start = 0;
    let mut offset = 0;
    for line in DATA.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let Some(rest) = line.strip_prefix("@ns\t") else {
            continue;
        };
        // The previous vocabulary's terms end where this line starts.
        if let Some(prev) = all.last_mut() {
            prev.body = &DATA[body_start..start];
        }
        body_start = offset;
        let mut f = rest.trim_end().split('\t');
        let (prefix, namespace) = (f.next().unwrap_or(""), f.next().unwrap_or(""));
        aliases.extend(f.map(|alias| (alias, all.len())));
        all.push(Vocabulary {
            prefix,
            namespace,
            body: &DATA[body_start..],
            terms: OnceLock::new(),
            index: OnceLock::new(),
            names: OnceLock::new(),
        });
    }
    let by_prefix: FxHashMap<&'static str, usize> =
        all.iter().enumerate().map(|(i, v)| (v.prefix, i)).collect();
    let mut by_namespace = FxHashMap::default();
    for (i, v) in all.iter().enumerate() {
        by_namespace.entry(v.namespace).or_insert(i);
    }
    for (alias, i) in aliases {
        by_namespace.entry(alias).or_insert(i);
    }
    Vocabularies {
        all,
        by_prefix,
        by_namespace,
    }
}

fn parse_term(line: &str, namespace: &str) -> Option<Term> {
    let mut f = line.strip_prefix("term\t")?.split('\t');
    let local = unescape(f.next()?);
    let (kind, datatype) = match f.next()? {
        "C" => (TermKind::Class, false),
        "D" => (TermKind::Class, true),
        "P" => (TermKind::Property, false),
        _ => (TermKind::Individual, false),
    };
    let deprecated = f.next()? == "D";
    let label = unescape(f.next().unwrap_or(""));
    let comment = unescape(f.next().unwrap_or(""));
    let mut list = || terms_of(f.next().unwrap_or(""), namespace);
    let (supers, domain, range) = (list(), list(), list());
    Some(Term {
        local,
        kind,
        datatype,
        deprecated,
        label,
        comment,
        supers,
        domain,
        range,
    })
}

/// A space-separated term list as written by tools/build-vocab.mjs: `local`
/// (same namespace), `prefix:local` (another vocabulary) or `<iri>`.
fn terms_of(field: &str, namespace: &str) -> Box<[String]> {
    field
        .split(' ')
        .filter(|t| !t.is_empty())
        .filter_map(|t| {
            if let Some(iri) = t.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
                return Some(iri.to_string());
            }
            match t.split_once(':') {
                Some((p, local)) => VOCABS
                    .by_prefix(p)
                    .map(|v| format!("{}{local}", v.namespace)),
                None => Some(format!("{namespace}{t}")),
            }
        })
        .collect()
}

fn unescape(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// [`EditBuf::within`] with no bound, for the tests.
#[cfg(test)]
pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    EditBuf::default().within(&a, &b, usize::MAX).unwrap_or(0)
}

/// The rows of the edit-distance table, kept between calls so a search over
/// many names allocates once.
#[derive(Default)]
pub(crate) struct EditBuf {
    before: Vec<usize>,
    prev: Vec<usize>,
    cur: Vec<usize>,
    /// Table cells computed, for the cost tests.
    #[cfg(test)]
    cells: u64,
}

impl EditBuf {
    /// The edit distance of `a` and `b` if it is at most `max`, else `None`,
    /// giving up as soon as a row is all above `max`. The distance allows
    /// adjacent transpositions (optimal string alignment): insertions,
    /// deletions, substitutions and swapping two neighbouring characters each
    /// cost 1, so `lable` is 1 from `label`. The cost is O(`max` x length):
    /// the common prefix and suffix are stripped, and only the cells within
    /// `max` of the diagonal are computed.
    pub(crate) fn within(&mut self, a: &[char], b: &[char], max: usize) -> Option<usize> {
        // Edit distance is at least the difference in length.
        if a.len().abs_diff(b.len()) > max {
            return None;
        }
        // A shared prefix or suffix costs nothing: a swap across its edge
        // would swap two equal characters.
        let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let (a, b) = (&a[p..], &b[p..]);
        let s = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        let (a, b) = (&a[..a.len() - s], &b[..b.len() - s]);
        // No distance exceeds the longer length; this keeps `max + 1` from overflowing.
        let max = max.min(a.len().max(b.len()));
        let over = max + 1;
        let m = b.len();
        #[cfg(test)]
        let cells = &mut self.cells;
        let Self {
            before, prev, cur, ..
        } = self;
        before.clear();
        before.resize(m + 1, over);
        prev.clear();
        prev.extend((0..=m).map(|j| j.min(over)));
        cur.clear();
        cur.resize(m + 1, over);
        for i in 1..=a.len() {
            let lo = i.saturating_sub(max).max(1);
            let hi = (i + max).min(m);
            // Cells outside the band stay at `over`; values are clamped to it.
            cur[lo - 1] = if lo == 1 { i.min(over) } else { over };
            let mut row_min = cur[lo - 1];
            for j in lo..=hi {
                #[cfg(test)]
                {
                    *cells += 1;
                }
                let mut d = (prev[j] + 1)
                    .min(cur[j - 1] + 1)
                    .min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    d = d.min(before[j - 2] + 1);
                }
                cur[j] = d.min(over);
                row_min = row_min.min(cur[j]);
            }
            // A path to the last cell crosses every row, and a swap from two
            // rows up costs no less than the substitution through the row
            // between, so one row all above `max` is enough.
            if row_min > max {
                return None;
            }
            if hi < m {
                cur[hi + 1] = over;
            }
            std::mem::swap(before, prev);
            std::mem::swap(prev, cur);
            // The reused row still holds the band edge of two rows up.
            if lo >= 2 {
                cur[lo - 2] = over;
            }
        }
        Some(prev[m]).filter(|d| *d <= max)
    }
}

/// Lowercased names, bucketed by length, to search for the ones near a
/// query. Built once from a set of names; each search then skips every name
/// whose length or letters rule it out before any distance is computed.
pub(crate) struct NameTable {
    chars: Vec<char>,
    /// Per name: start in `chars`, length, and a letter signature.
    spans: Vec<(u32, u32, u64)>,
    by_len: BTreeMap<u32, Vec<u32>>,
}

/// One bit per (hashed) character: names far apart share few bits.
fn signature(chars: &[char]) -> u64 {
    chars.iter().fold(0, |m, c| {
        m | 1 << (u32::from(*c).wrapping_mul(0x9E37_79B1) >> 26)
    })
}

fn lowered(s: &str, out: &mut Vec<char>) {
    if s.is_ascii() {
        out.extend(s.bytes().map(|b| b.to_ascii_lowercase() as char));
    } else {
        out.extend(s.to_lowercase().chars());
    }
}

impl NameTable {
    /// The table of `names`; a name's number is its position here.
    pub(crate) fn new<'a>(names: impl Iterator<Item = &'a str>) -> Self {
        let mut table = NameTable {
            chars: Vec::new(),
            spans: Vec::new(),
            by_len: BTreeMap::new(),
        };
        for (i, name) in names.enumerate() {
            let start = table.chars.len();
            lowered(name, &mut table.chars);
            let len = table.chars.len() - start;
            let sig = signature(&table.chars[start..]);
            table.spans.push((start as u32, len as u32, sig));
            table.by_len.entry(len as u32).or_default().push(i as u32);
        }
        table
    }

    /// Calls `found(name number, distance)` for every name at edit distance
    /// at most `max` from `query` (compared in lowercase), in no set order.
    pub(crate) fn search(
        &self,
        query: &str,
        max: usize,
        buf: &mut EditBuf,
        mut found: impl FnMut(usize, usize),
    ) {
        let mut q = Vec::with_capacity(query.len());
        lowered(query, &mut q);
        let sig = signature(&q);
        let lo = (q.len().saturating_sub(max)).min(u32::MAX as usize) as u32;
        let hi = (q.len().saturating_add(max)).min(u32::MAX as usize) as u32;
        for ids in self.by_len.range(lo..=hi).map(|(_, ids)| ids) {
            for &i in ids {
                let (start, len, s) = self.spans[i as usize];
                // Each edit removes at most one kind of character from either side.
                if (sig & !s).count_ones() as usize > max || (s & !sig).count_ones() as usize > max
                {
                    continue;
                }
                let name = &self.chars[start as usize..(start + len) as usize];
                if let Some(d) = buf.within(&q, name, max) {
                    found(i as usize, d);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `D` row is a class with the datatype flag; a `C` row is a class
    /// without it.
    #[test]
    fn a_datatype_row_is_a_class_that_is_a_datatype() {
        let term = |iri: &str| {
            let (v, local) = VOCABS.lookup(iri).unwrap();
            let t = v.term(local).unwrap();
            (t.kind, t.datatype)
        };
        let geo = "http://www.opengis.net/ont/geosparql#";
        assert_eq!(term(&format!("{geo}wktLiteral")), (TermKind::Class, true));
        assert_eq!(term(&format!("{geo}Geometry")), (TermKind::Class, false));
        assert_eq!(
            term("http://xmlns.com/foaf/0.1/Person"),
            (TermKind::Class, false)
        );
        assert_eq!(term(&format!("{RDF}langString")), (TermKind::Class, true));
    }

    #[test]
    fn a_swap_of_neighbours_is_one_edit() {
        assert_eq!(edit_distance("lable", "label"), 1);
        assert_eq!(edit_distance("ab", "ba"), 1);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("ca", "abc"), 3);
    }

    #[test]
    fn a_bounded_distance_is_the_distance_or_none() {
        let words = [
            "",
            "a",
            "ab",
            "ba",
            "label",
            "lable",
            "labels",
            "lbl",
            "Étiquette",
            "etiquette",
            "audio:album",
            "audio:albm",
            "pump-12",
            "pump-13",
            "kitten",
            "sitting",
            "ca",
            "abc",
        ];
        let mut buf = EditBuf::default();
        for a in words {
            for b in words {
                let (ca, cb): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
                let d = edit_distance(a, b);
                for max in 0..5 {
                    assert_eq!(
                        buf.within(&ca, &cb, max),
                        (d <= max).then_some(d),
                        "{a} {b} {max}"
                    );
                }
            }
        }
    }

    /// The optimal-string-alignment distance from the whole table, unbounded.
    fn full_table(a: &[char], b: &[char]) -> usize {
        let mut t = vec![vec![0; b.len() + 1]; a.len() + 1];
        for (i, row) in t.iter_mut().enumerate() {
            row[0] = i;
        }
        t[0] = (0..=b.len()).collect();
        for i in 1..=a.len() {
            for j in 1..=b.len() {
                let mut d = (t[i - 1][j] + 1)
                    .min(t[i][j - 1] + 1)
                    .min(t[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    d = d.min(t[i - 2][j - 2] + 1);
                }
                t[i][j] = d;
            }
        }
        t[a.len()][b.len()]
    }

    #[test]
    fn a_banded_distance_matches_the_full_table() {
        // Every string over {a, b, c} up to length 4, so swaps land at the
        // band's edge and at the edge of the stripped prefix and suffix.
        let mut all: Vec<Vec<char>> = vec![Vec::new()];
        let mut layer = all.clone();
        for _ in 0..4 {
            layer = layer
                .iter()
                .flat_map(|w| ['a', 'b', 'c'].map(|c| [w.as_slice(), &[c]].concat()))
                .collect();
            all.extend(layer.clone());
        }
        let mut buf = EditBuf::default();
        for (xaby, xbay) in [("xaby", "xbay"), ("aab", "aba"), ("xabcy", "xbacy")] {
            all.push(xaby.chars().collect());
            all.push(xbay.chars().collect());
        }
        for a in &all {
            for b in &all {
                let d = full_table(a, b);
                for max in 0..5 {
                    assert_eq!(
                        buf.within(a, b, max),
                        (d <= max).then_some(d),
                        "{a:?} {b:?} {max}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_bounded_distance_costs_the_band_not_the_table() {
        // A zero run of length `l` between each name's head and tail.
        let cells = |l: usize, [ha, ta, hb, tb]: [&str; 4], want: Option<usize>| {
            let z = "0".repeat(l);
            let a: Vec<char> = format!("{ha}{z}{ta}").chars().collect();
            let b: Vec<char> = format!("{hb}{z}{tb}").chars().collect();
            let mut buf = EditBuf::default();
            assert_eq!(buf.within(&a, &b, 2), want);
            buf.cells
        };
        let shapes = [
            (["", "InvalidResource", "", "ValidResource1"], None),
            (["ab", "c", "ba", "d"], Some(2)),
        ];
        for (parts, want) in shapes {
            let (one, two) = (cells(10_000, parts, want), cells(20_000, parts, want));
            assert!(one <= 5 * (10_000 + 20), "{one} cells");
            assert!(two as f64 <= 2.1 * one as f64, "{one} cells, then {two}");
        }
    }

    #[test]
    fn a_name_table_finds_what_a_full_scan_finds() {
        let names: Vec<String> = VOCABS
            .by_prefix("foaf")
            .unwrap()
            .terms()
            .iter()
            .map(|t| t.local.clone())
            .chain(["Étiquette".to_string(), "ÉTIQUETTE2".to_string()])
            .collect();
        let table = NameTable::new(names.iter().map(String::as_str));
        let mut buf = EditBuf::default();
        for probe in [
            "nmae",
            "Name",
            "etiquette",
            "mbox_sha1sumx",
            "x",
            "",
            "KNOWS",
        ] {
            for max in 1..=3 {
                let mut got = Vec::new();
                table.search(probe, max, &mut buf, |i, d| got.push((i, d)));
                got.sort_unstable();
                let want: Vec<(usize, usize)> = names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| (i, edit_distance(&probe.to_lowercase(), &n.to_lowercase())))
                    .filter(|(_, d)| *d <= max)
                    .collect();
                assert_eq!(got, want, "{probe} {max}");
            }
        }
    }

    #[test]
    fn every_vocabulary_has_terms() {
        for v in &VOCABS.all {
            assert!(!v.terms().is_empty(), "{} has no terms", v.prefix);
        }
        // GeoSPARQL's function and rule namespaces have no terms and no source.
        assert!(VOCABS.by_prefix("geof").is_none());
        assert!(
            VOCABS
                .lookup("http://www.opengis.net/def/function/geosparql/sfWithin")
                .is_none()
        );
    }

    #[test]
    fn a_local_name_may_hold_a_colon() {
        let og = "http://ogp.me/ns#";
        assert_eq!(
            split_namespace("http://ogp.me/ns#audio:album"),
            (og, "audio:album")
        );
        let (v, local) = VOCABS.lookup("http://ogp.me/ns#audio:album").unwrap();
        assert_eq!((v.prefix, local), ("og", "audio:album"));
        assert!(v.term(local).is_some());
        assert!(v.term("audio:albm").is_none());
        assert_eq!(v.suggest("audio:albm").unwrap().local, "audio:album");
        // Unregistered namespaces still split at the last delimiter.
        assert_eq!(
            split_namespace("http://example.org/ns#a:b"),
            ("http://example.org/ns#a:", "b")
        );
        assert_eq!(split_namespace("urn:x"), ("urn:", "x"));
        // A trailing colon does not make a local name, nor does a path.
        assert!(
            VOCABS
                .lookup("http://purl.org/dc/terms/language:")
                .is_none()
        );
        assert!(VOCABS.lookup("http://ogp.me/ns#audio:").is_none());
        assert!(
            VOCABS
                .lookup("https://schema.org/docs/collab/MBZ")
                .is_none()
        );
        assert!(VOCABS.lookup("http://xmlns.com/foaf/0.1/a/b").is_none());
        assert_eq!(split_namespace("nodelimiter"), ("", "nodelimiter"));
        assert_eq!(
            split_namespace("http://xmlns.com/foaf/0.1/"),
            ("http://xmlns.com/foaf/0.1/", "")
        );
    }

    #[test]
    fn the_two_namespace_rules_differ_where_they_should() {
        use crate::syntax::names::declarable_namespace;
        assert_eq!(
            declarable_namespace("http://xmlns.com/foaf/0.1/Person"),
            Some("http://xmlns.com/foaf/0.1/")
        );
        assert_eq!(declarable_namespace("http://example.org"), None);
        assert_eq!(declarable_namespace("http://example.org/a?x=/y"), None);
        // The vocabulary rule always gives a namespace, even with no delimiter.
        assert_eq!(split_namespace("nodelimiter").0, "");
        assert_eq!(
            split_namespace("http://ogp.me/ns#audio:album").0,
            "http://ogp.me/ns#"
        );
    }

    #[test]
    fn https_schema_org_is_schema() {
        let (v, local) = VOCABS.lookup("https://schema.org/Person").unwrap();
        assert_eq!((v.prefix, local), ("schema", "Person"));
        assert!(v.term(local).is_some());
        // The namespace the IRI has, not the vocabulary's.
        let (_, ns, _) = VOCABS.split("https://schema.org/Person").unwrap();
        assert_eq!(
            (v.namespace, ns),
            ("http://schema.org/", "https://schema.org/")
        );
        assert_eq!(
            VOCABS.by_namespace("https://schema.org/").unwrap().prefix,
            "schema"
        );
        assert_eq!(
            VOCABS.lookup("http://schema.org/Person").unwrap().0.prefix,
            "schema"
        );
    }

    #[test]
    fn an_alias_namespace_is_its_vocabulary() {
        for ns in [
            "https://ref.gs1.org/voc/",
            "https://gs1.org/voc/",
            "https://www.gs1.org/voc/",
        ] {
            let iri = format!("{ns}Product");
            let (v, local) = VOCABS.lookup(&iri).unwrap();
            assert_eq!((v.prefix, local), ("gs1", "Product"), "{ns}");
            assert!(v.term(local).is_some(), "{ns}");
        }
        // The message names the vocabulary's own namespace.
        assert_eq!(
            VOCABS.by_prefix("gs1").unwrap().namespace,
            "https://ref.gs1.org/voc/"
        );
        let (v, local) = VOCABS
            .lookup("https://www.geonames.org/ontology#Feature")
            .unwrap();
        assert_eq!((v.prefix, local), ("gn", "Feature"));
        assert!(v.term(local).is_some());
        // DPV left its W3C namespace; nothing is checked there.
        assert!(VOCABS.by_namespace("http://www.w3.org/ns/dpv#").is_none());
        assert!(VOCABS.lookup("http://www.w3.org/ns/dpv#Purpose").is_none());
        assert_eq!(
            VOCABS
                .lookup("https://w3id.org/dpv#Purpose")
                .unwrap()
                .0
                .prefix,
            "dpv"
        );
    }

    #[test]
    fn dbo_names_are_ascii() {
        let dbo = VOCABS.by_prefix("dbo").unwrap();
        let odd: Vec<_> = dbo
            .terms()
            .iter()
            .filter(|t| !t.local.is_ascii())
            .map(|t| &t.local)
            .collect();
        assert!(odd.is_empty(), "{odd:?}");
    }

    #[test]
    fn shacl_keeps_its_js_terms() {
        let sh = VOCABS.by_prefix("sh").unwrap();
        let js = [
            "js",
            "JSConstraint",
            "JSConstraint-js",
            "JSConstraintComponent",
            "JSExecutable",
            "JSFunction",
            "jsFunctionName",
            "jsLibrary",
            "JSLibrary",
            "jsLibraryURL",
            "JSRule",
            "JSTarget",
            "JSTargetType",
            "JSValidator",
        ];
        for local in js {
            assert!(sh.term(local).is_some(), "sh:{local}");
        }
        // And no other: a new one would be missing from the list above.
        let named = |t: &&Term| t.local.to_ascii_lowercase().starts_with("js");
        assert_eq!(sh.terms().iter().filter(named).count(), js.len());
    }

    #[test]
    fn rdf_answers_every_container_membership_property() {
        let rdf = VOCABS.by_namespace(RDF).unwrap();
        for local in ["_1", "_12"] {
            let t = rdf.term(local).unwrap_or_else(|| panic!("rdf:{local}"));
            assert_eq!(t.kind, TermKind::Property);
            assert_eq!(&*t.supers, ["http://www.w3.org/2000/01/rdf-schema#member"]);
        }
        for local in ["_0", "_01", "_x", "_"] {
            assert!(rdf.term(local).is_none(), "rdf:{local}");
        }
        for v in VOCABS.all.iter().filter(|v| v.namespace != RDF) {
            assert!(v.term("_1").is_none(), "{}:_1", v.prefix);
        }
        // The list does not grow: completion and "did you mean" read it.
        assert!(rdf.terms().iter().all(|t| !t.local.starts_with('_')));
    }

    #[test]
    fn foaf_by_namespace() {
        let (v, local) = VOCABS.lookup("http://xmlns.com/foaf/0.1/Person").unwrap();
        assert_eq!(v.prefix, "foaf");
        assert_eq!(v.term(local).unwrap().kind, TermKind::Class);
        assert_eq!(v.suggest("Persn").unwrap().local, "Person");
        assert_eq!(v.suggest("Preson").unwrap().local, "Person");
    }

    #[test]
    fn terms_carry_domain_range_and_supers() {
        let (v, local) = VOCABS.lookup("http://xmlns.com/foaf/0.1/knows").unwrap();
        let t = v.term(local).unwrap();
        assert_eq!(&*t.range, ["http://xmlns.com/foaf/0.1/Person"]);
        assert_eq!(&*t.domain, ["http://xmlns.com/foaf/0.1/Person"]);
        let (v, local) = VOCABS.lookup("http://xmlns.com/foaf/0.1/Person").unwrap();
        let supers = &v.term(local).unwrap().supers;
        assert!(
            supers
                .iter()
                .any(|s| s == "http://xmlns.com/foaf/0.1/Agent"),
            "{supers:?}"
        );
    }

    #[test]
    fn suggest_matches_the_unpruned_search() {
        let full = |v: &'static Vocabulary, local: &str| {
            let lower = local.to_lowercase();
            let max = (local.chars().count() / 3).clamp(1, 3);
            v.terms()
                .iter()
                .map(|t| (edit_distance(&lower, &t.local.to_lowercase()), t))
                .filter(|(d, _)| *d <= max)
                .min_by_key(|(d, t)| (*d, t.local.len()))
                .map(|(_, t)| t.local.as_str())
        };
        for v in &VOCABS.all {
            for t in v.terms().iter().step_by(7).take(40) {
                let l = &t.local;
                for probe in [
                    format!("{l}x"),
                    l.chars().skip(1).collect::<String>(),
                    l.to_uppercase(),
                    format!("{l}Zzz"),
                    l.chars().rev().collect::<String>(),
                ] {
                    assert_eq!(
                        v.suggest(&probe).map(|t| t.local.as_str()),
                        full(v, &probe),
                        "{}:{probe}",
                        v.prefix
                    );
                }
            }
        }
    }

    #[test]
    fn custom_namespace_is_unknown() {
        assert!(
            VOCABS
                .lookup("https://ontology.example.com/core/fillsSlot")
                .is_none()
        );
    }
}
