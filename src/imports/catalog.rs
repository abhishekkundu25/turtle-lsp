//! `catalog-v001.xml` (Protégé convention): IRI to file or URL mappings.

use super::load::names_host;
use super::*;
use crate::syntax::{IRI_BYTES_PER_BYTE, MIN_IRI_BYTES};

// ---- catalogs ----

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    File(PathBuf),
    Url(String),
}

/// `<uri name=... uri=...>` entries of every catalog-v001.xml under the roots;
/// the first catalog (by path) that maps an IRI wins.
#[derive(Default)]
pub(crate) struct Catalog {
    map: FxHashMap<String, (Target, PathBuf)>,
}

#[cfg(test)]
thread_local! {
    /// How many times this thread walked the folders ([`Catalog::scan`]).
    pub(super) static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Catalog {
    pub(crate) fn scan(roots: &[PathBuf]) -> Catalog {
        #[cfg(test)]
        SCANS.with(|c| c.set(c.get() + 1));
        let mut files = Vec::new();
        let mut stack: Vec<PathBuf> = roots.to_vec();
        let mut seen = 0usize;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                seen += 1;
                if seen > MAX_FILES * 4 {
                    stack.clear();
                    break;
                }
                let name = e.file_name();
                let name = name.to_string_lossy();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() {
                    if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_ref()) {
                        stack.push(e.path());
                    }
                } else if ft.is_file() && name == CATALOG_FILE {
                    files.push(e.path());
                }
            }
        }
        files.sort();
        let mut c = Catalog::default();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            let dir = f.parent().unwrap_or(Path::new(""));
            for (name, target) in parse_catalog(&text, dir) {
                c.map
                    .entry(norm(&name).to_string())
                    .or_insert((target, f.clone()));
            }
        }
        c
    }

    pub(super) fn lookup(&self, iri: &str) -> Option<(&Target, &PathBuf)> {
        self.map.get(norm(iri)).map(|(t, f)| (t, f))
    }
}

#[cfg(test)]
thread_local! {
    /// Bytes of base URLs [`parse_catalog`] made or copied on this thread.
    static BASE_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn base_bytes(base: &Option<url::Url>) {
    BASE_BYTES.with(|c| c.set(c.get() + base.as_ref().map_or(0, |b| b.as_str().len())));
}

/// The bytes that the URLs a catalog's text makes may still take, `None` when
/// they are spent.
struct Room {
    left: Option<usize>,
    /// The length of the folder's URL: no part of the text, so a long path
    /// takes nothing from an ordinary catalog.
    dir: usize,
}

impl Room {
    /// `reference` resolved against `base`; `None` when it does not resolve,
    /// or when the bytes are spent.
    fn join(&mut self, base: &url::Url, reference: &str) -> Option<url::Url> {
        let left = self.left?;
        let url = base.join(reference).ok()?;
        self.left = left.checked_sub(url.as_str().len().saturating_sub(self.dir));
        self.left.map(|_| url)
    }
}

/// The `<uri name="..." uri="..."/>` entries of an XML catalog (in the OASIS
/// catalog namespace or in none), with targets resolved against `dir` and
/// the `xml:base` in scope. Anything else is ignored. The URLs resolved have
/// the budget of a parse's IRIs ([`IRI_BYTES_PER_BYTE`]), as a long
/// `xml:base` would be copied into every entry: past it, a relative entry
/// maps nothing.
pub fn parse_catalog(text: &str, dir: &Path) -> Vec<(String, Target)> {
    use crate::rdfxml::xml::{Event, Ns, Prolog, Scanner, XML_NS};
    const CATALOG_NS: &str = "urn:oasis:names:tc:entity:xmlns:xml:catalog";
    let mut out = Vec::new();
    let prolog = Prolog::read(text);
    let mut scanner = Scanner::new(text, &prolog);
    // The base of each open element, innermost last, shared: only an
    // `xml:base` makes a new one.
    let mut bases = vec![crate::workspace::file_url_of(dir, true).map(std::rc::Rc::new)];
    let mut room = Room {
        left: Some(text.len().saturating_mul(IRI_BYTES_PER_BYTE) + MIN_IRI_BYTES),
        dir: bases[0].as_ref().map_or(0, |b| b.as_str().len()),
    };
    loop {
        let tag = match scanner.next() {
            Event::Eof => break,
            Event::Start(tag) => tag,
            Event::End(_) => {
                bases.pop();
                continue;
            }
            _ => continue,
        };
        let attr = |ns: Option<&str>, local: &str| {
            tag.attrs
                .iter()
                .find(|a| a.name.ns() == ns && a.name.local() == local)
                .map(|a| a.value.text.to_string())
        };
        let outer = bases.last().cloned().flatten();
        let base = match attr(Some(XML_NS), "base") {
            Some(b) => {
                let made = match outer {
                    Some(o) => room.join(&o, &b),
                    None => url::Url::parse(&b).ok(),
                };
                #[cfg(test)]
                base_bytes(&made);
                made.map(std::rc::Rc::new)
            }
            None => outer,
        };
        bases.push(base.clone());
        let entry = tag.name.local() == "uri"
            && match &tag.name.ns {
                Ns::Bound(ns) => &**ns == CATALOG_NS,
                Ns::Unbound => true,
                Ns::Unknown => false,
            };
        let (true, Some(name), Some(uri)) = (entry, attr(None, "name"), attr(None, "uri")) else {
            continue;
        };
        let target = match url::Url::parse(&uri) {
            Ok(u) if u.scheme() == "file" => file_target(&u, &uri),
            // A one-letter scheme is a Windows drive.
            Ok(u) if u.scheme().len() == 1 => Some(Target::File(dir.join(&uri))),
            Ok(_) => Some(Target::Url(uri)),
            _ => match base.and_then(|b| room.join(&b, &uri)) {
                _ if room.left.is_none() => None,
                // `//server/share/x.ttl` is a reference to a host; an
                // `xml:base` may be a web address.
                Some(u) if u.scheme() != "file" || names_host(&u).is_some() => {
                    Some(Target::Url(u.to_string()))
                }
                joined => joined
                    .and_then(|u| crate::workspace::file_path_of(&u))
                    .or_else(|| Some(dir.join(&uri)))
                    .map(Target::File),
            },
        };
        if let Some(t) = target {
            out.push((name, t));
        }
    }
    out
}

/// The target of a `file:` URL: its file, or, when it names a host, the URL
/// itself, which loading refuses (see `fs_policy`) with an answer rather
/// than a mapping that silently goes nowhere, or, on Windows, to a share.
fn file_target(u: &url::Url, uri: &str) -> Option<Target> {
    if names_host(u).is_some() {
        return Some(Target::Url(uri.to_string()));
    }
    crate::workspace::file_path_of(u).map(Target::File)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_entries_resolve_relative_to_the_catalog() {
        let dir = Path::new(if cfg!(windows) { "C:\\p\\q" } else { "/p/q" });
        let xml = r#"<?xml version="1.0"?>
<catalog prefer="public" xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <!-- <uri name="http://ex.com/hidden" uri="no.ttl"/> -->
  <uri id="Imports Wizard Entry" name="http://ex.com/a" uri="vendor/a%20b.ttl"/>
  <uri name='http://ex.com/b?x=1&amp;y=2' uri="../b.owl" />
  <uri name="http://ex.com/c" uri="https://mirror.example.com/c.ttl"/>
  <uriSuffix uriSuffix="x" uri="y"/>
</catalog>"#;
        let got = parse_catalog(xml, dir);
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[0].0, "http://ex.com/a");
        assert_eq!(got[0].1, Target::File(dir.join("vendor").join("a b.ttl")));
        assert_eq!(got[1].0, "http://ex.com/b?x=1&y=2");
        assert_eq!(got[1].1, Target::File(dir.parent().unwrap().join("b.owl")));
        assert_eq!(
            got[2].1,
            Target::Url("https://mirror.example.com/c.ttl".into())
        );
        // Garbage never panics.
        for s in [
            "<uri",
            "<uri name=\"a",
            "<uri name='a' uri=",
            "&#xZZ;<uri name=\"&#x41;\" uri=\"x\">",
        ] {
            let _ = parse_catalog(s, dir);
        }
    }

    fn dir() -> &'static Path {
        Path::new(if cfg!(windows) { "C:\\p\\q" } else { "/p/q" })
    }

    #[test]
    fn a_prefixed_catalog_entry_maps_like_one_in_the_default_namespace() {
        let xml = r#"<cat:catalog xmlns:cat="urn:oasis:names:tc:entity:xmlns:xml:catalog"><cat:uri name="urn:book" uri="book.xml"/></cat:catalog>"#;
        assert_eq!(
            parse_catalog(xml, dir()),
            [("urn:book".to_string(), Target::File(dir().join("book.xml")))]
        );
    }

    #[test]
    fn xml_base_on_catalog_group_and_uri_rebases_relative_uris() {
        let xml = r#"<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog" xml:base="">
  <group xml:base=".lib/">
    <uri name="http://ex.com/j" uri="j.jsonld"/>
    <uri name="http://ex.com/k" uri="k.ttl" xml:base="https://mirror.example.com/o/"/>
  </group>
  <uri name="http://ex.com/l" uri="l.ttl"/>
</catalog>"#;
        assert_eq!(
            parse_catalog(xml, dir()),
            [
                (
                    "http://ex.com/j".to_string(),
                    Target::File(dir().join(".lib").join("j.jsonld"))
                ),
                (
                    "http://ex.com/k".to_string(),
                    Target::Url("https://mirror.example.com/o/k.ttl".into())
                ),
                (
                    "http://ex.com/l".to_string(),
                    Target::File(dir().join("l.ttl"))
                ),
            ]
        );
    }

    /// Neon review of PR 12, finding 3: a Windows drive path is a file, not
    /// a URL with the scheme `c`.
    #[test]
    fn a_windows_drive_path_is_a_file() {
        for uri in [r"C:\ws\a.ttl", "C:/ws/a.ttl"] {
            let xml = format!(r#"<catalog><uri name="http://ex.com/a" uri="{uri}"/></catalog>"#);
            let want = Target::File(dir().join(uri));
            assert_eq!(
                parse_catalog(&xml, dir()),
                [("http://ex.com/a".into(), want)]
            );
        }
    }

    /// Neon review of PR 12, finding 3: an absolute `xml:base` holds where
    /// the catalog's folder has no URL (a relative one).
    #[test]
    fn an_absolute_xml_base_needs_no_folder_url() {
        let xml = r#"<catalog xml:base="https://mirror.example.com/o/"><uri name="http://ex.com/k" uri="k.ttl"/></catalog>"#;
        let want = Target::Url("https://mirror.example.com/o/k.ttl".into());
        assert_eq!(
            parse_catalog(xml, Path::new("rel")),
            [("http://ex.com/k".into(), want)]
        );
    }

    /// Under a long `xml:base`, an element costs what it holds, not the
    /// base again: twice the base and twice the elements, at most twice
    /// the work (the chaos test's "long base" OWL/XML document took 5 to 7
    /// times PR 11's time in `parse_catalog`).
    #[test]
    fn a_long_xml_base_is_not_copied_for_each_element() {
        let work = |n: usize| {
            let xml = format!(
                r#"<catalog xml:base="http://ex.com/{}/">{}<uri name="http://ex.com/a" uri="a.ttl"/></catalog>"#,
                "a".repeat(n),
                "<group/>".repeat(n)
            );
            BASE_BYTES.with(|c| c.set(0));
            assert_eq!(parse_catalog(&xml, dir()).len(), 1);
            BASE_BYTES.with(|c| c.get())
        };
        let (small, big) = (work(2_000), work(4_000));
        assert!(big as f64 <= 2.05 * small as f64, "{small} then {big}");
    }

    /// A long `xml:base` is part of every relative entry's target: together
    /// they are bounded by the text, on the catalog, on each entry and
    /// nested. An entry past the bound maps nothing, not another file; an
    /// absolute one needs no base and is kept.
    #[test]
    fn the_targets_under_a_long_xml_base_are_bounded() {
        let long = format!("https://mirror.example.com/{}/", "a".repeat(100_000));
        let entries = |own: &str| -> String {
            (0..2_000)
                .map(|i| format!(r#"<uri{own} name="http://ex.com/{i}" uri="{i}.ttl"/>"#))
                .collect()
        };
        let absolute = r#"<uri name="http://ex.com/abs" uri="https://ex.com/abs.ttl"/>"#;
        let nested = format!(
            "{}{}{}",
            r#"<group xml:base="b/">"#.repeat(200),
            entries(""),
            "</group>".repeat(200)
        );
        for (body, bases) in [
            (entries(""), 0),
            (entries(r#" xml:base="b/""#), 1),
            (nested, 200),
        ] {
            let xml = format!(r#"<catalog xml:base="{long}">{body}{absolute}</catalog>"#);
            let mut got = parse_catalog(&xml, dir());
            let want = Target::Url("https://ex.com/abs.ttl".into());
            assert_eq!(got.pop(), Some(("http://ex.com/abs".into(), want)));
            let mut bytes = 0;
            for (i, (name, target)) in got.iter().enumerate() {
                assert_eq!(*name, format!("http://ex.com/{i}"));
                let url = format!("{long}{}{i}.ttl", "b/".repeat(bases));
                assert!(*target == Target::Url(url.clone()), "entry {i}, {bases}");
                bytes += url.len();
            }
            assert!(got.len() < 2_000, "{bases}");
            // And the folder's URL for each, which the bound leaves out.
            let limit = 16 * xml.len() + (1 << 20) + 32 * got.len();
            assert!(bytes <= limit, "{bases}: {bytes}");
            assert_eq!(got.is_empty(), bases == 200, "{bases}");
        }
    }

    /// An ordinary catalog, however long, is inside that bound, also in a
    /// folder with a long path (at 9 bytes a letter in its URL).
    #[test]
    fn a_catalog_of_many_entries_is_read_whole() {
        let base = "https://mirror.example.com/a/long/enough/path/to/the/ontologies/";
        let entries: String = (0..20_000)
            .map(|i| format!(r#"<uri name="http://ex.com/{i}" uri="{i}.ttl"/>"#))
            .collect();
        for open in [
            "<catalog>".to_string(),
            format!(r#"<catalog xml:base="{base}">"#),
        ] {
            let got = parse_catalog(&format!("{open}{entries}</catalog>"), dir());
            assert_eq!(got.len(), 20_000, "{open}");
        }
        let deep = dir().join(vec!["\u{6587}".repeat(80); 4].join("/"));
        let got = parse_catalog(&format!("<catalog>{entries}</catalog>"), &deep);
        assert_eq!(got.len(), 20_000);
        assert_eq!(got[19_999].1, Target::File(deep.join("19999.ttl")));
    }

    #[test]
    fn every_spelling_of_a_catalog_maps_the_same() {
        let plain = r#"<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog"><uri name="http://ex.com/a&amp;b" uri="a.ttl"/><uri name="http://ex.com/c" uri="https://mirror.example.com/c.ttl"/></catalog>"#;
        let want = parse_catalog(plain, dir());
        assert_eq!(want.len(), 2, "{want:?}");
        for xml in [
            r#"<c:catalog xmlns:c="urn:oasis:names:tc:entity:xmlns:xml:catalog"><c:uri name="http://ex.com/a&amp;b" uri="a.ttl"/><c:uri name="http://ex.com/c" uri="https://mirror.example.com/c.ttl"/></c:catalog>"#,
            r#"<catalog><uri name="http://ex.com/a&amp;b" uri="a.ttl"/><uri name="http://ex.com/c" uri="https://mirror.example.com/c.ttl"/></catalog>"#,
            r#"<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog"><group><uri name="http://ex.com/a&amp;b" uri="a.ttl"/></group><!-- <uri name="x" uri="y"/> --><uri name="http://ex.com/c" uri="https://mirror.example.com/c.ttl"/></catalog>"#,
            "<!DOCTYPE catalog [<!ENTITY m 'https://mirror.example.com/'>]>\n<catalog xmlns=\"urn:oasis:names:tc:entity:xmlns:xml:catalog\"><uri name=\"http://ex.com/a&#38;b\" uri=\"a.ttl\"/><uri name=\"http://ex.com/c\" uri=\"&m;c.ttl\"/></catalog>",
            &format!("\u{feff}{plain}"),
            &format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<!DOCTYPE catalog PUBLIC \"-//OASIS//DTD XML Catalogs V1.1//EN\" \"http://www.oasis-open.org/committees/entity/release/1.1/catalog.dtd\">\n{plain}"
            ),
        ] {
            assert_eq!(parse_catalog(xml, dir()), want, "{xml}");
        }
        // A `uri` in another namespace is no catalog entry.
        let other = r#"<catalog xmlns:x="http://example.org/x"><x:uri name="http://ex.com/a" uri="a.ttl"/></catalog>"#;
        assert_eq!(parse_catalog(other, dir()), []);
    }
}
