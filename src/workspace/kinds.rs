//! What kind of file a path names, from one table ([`ROWS`]).
//!
//! A row is an extension or a whole file name, the kind it gives and its
//! letter-case rule: RDF, import-source and JSON extensions are read in any
//! case (`Data.TTL` is Turtle), SPARQL extensions and the catalog's name only
//! as written (`a.RQ` is not SPARQL). The extension is what follows the last
//! `.` of the last part of a path or URI (after the last `/` or `\`). Every
//! row is a file the server watches: `server::WATCHED_FILES` is the glob of
//! all rows, and a test checks it. `Syntax::from_extension` and
//! `Syntax::by_content` keep their own lists, as the syntax core cannot read
//! the workspace; a test checks them against the RDF and ontology rows.

use crate::imports::CATALOG_FILE;
use crate::settings::SETTINGS_FILE;
use crate::syntax::Syntax;
use std::path::Path;

/// What a file is to this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileKind {
    /// An RDF document in this syntax.
    Rdf(Syntax),
    /// A SPARQL query or update.
    Sparql,
    /// RDF whose syntax its content gives (`.owl`, `.rdf`): RDF/XML, or
    /// Turtle, JSON-LD, OWL Functional syntax or OWL/XML under that name
    /// (`Syntax::of`). A workspace file,
    /// read and never written, and an `owl:imports` target through a
    /// catalog.
    Ontology,
    /// A catalog mapping import IRIs to files ([`CATALOG_FILE`]).
    Catalog,
    /// A `.json` file: a JSON-LD context, or the settings file.
    Json,
}

/// What a row matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pattern {
    /// The text after the last `.` of the file name.
    Extension(&'static str),
    /// The whole file name.
    Name(&'static str),
}

/// How a row's text is compared with a path's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Case {
    /// In any letter case.
    Any,
    /// As written (every row is written in lower case).
    Exact,
}

/// One row of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) pattern: Pattern,
    pub(crate) kind: FileKind,
    pub(crate) case: Case,
}

const fn ext(ext: &'static str, kind: FileKind, case: Case) -> Row {
    Row {
        pattern: Pattern::Extension(ext),
        kind,
        case,
    }
}

/// Every kind of file the server reads, in the order of `WATCHED_FILES`.
pub(crate) const ROWS: &[Row] = &[
    ext("ttl", FileKind::Rdf(Syntax::Turtle), Case::Any),
    ext("turtle", FileKind::Rdf(Syntax::Turtle), Case::Any),
    ext("trig", FileKind::Rdf(Syntax::TriG), Case::Any),
    ext("nt", FileKind::Rdf(Syntax::NTriples), Case::Any),
    ext("nq", FileKind::Rdf(Syntax::NQuads), Case::Any),
    ext("jsonld", FileKind::Rdf(Syntax::JsonLd), Case::Any),
    ext("json", FileKind::Json, Case::Any),
    ext("rdf", FileKind::Ontology, Case::Any),
    ext("owl", FileKind::Ontology, Case::Any),
    ext("ofn", FileKind::Rdf(Syntax::OwlFunctional), Case::Any),
    ext("owx", FileKind::Rdf(Syntax::OwlXml), Case::Any),
    ext("rq", FileKind::Sparql, Case::Exact),
    ext("sparql", FileKind::Sparql, Case::Exact),
    ext("ru", FileKind::Sparql, Case::Exact),
    Row {
        pattern: Pattern::Name(CATALOG_FILE),
        kind: FileKind::Catalog,
        case: Case::Exact,
    },
];

impl FileKind {
    /// The kind of file a path or URI names, by the first row that matches.
    pub(crate) fn of(path: &str) -> Option<FileKind> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let ext = name.rsplit_once('.').map(|(_, ext)| ext);
        ROWS.iter()
            .find(|row| {
                let seen = match row.pattern {
                    Pattern::Extension(_) => ext,
                    Pattern::Name(_) => Some(name),
                };
                seen.is_some_and(|s| row.matches(s))
            })
            .map(|row| row.kind)
    }

    /// [`FileKind::of`] a path on disk.
    pub(crate) fn of_path(path: &Path) -> Option<FileKind> {
        FileKind::of(&path.to_string_lossy())
    }
}

impl Row {
    fn matches(&self, seen: &str) -> bool {
        let (Pattern::Extension(text) | Pattern::Name(text)) = self.pattern;
        match self.case {
            Case::Any => seen.eq_ignore_ascii_case(text),
            Case::Exact => seen == text,
        }
    }
}

/// A file this server reads as RDF: `.ttl`, `.turtle`, `.trig`, `.nt`, `.nq`,
/// `.jsonld`, `.owl`, `.rdf`, `.ofn` (OWL Functional syntax) or `.owx`
/// (OWL/XML), the axioms of the last two read as RDF, in any letter case.
pub(crate) fn is_rdf_file(path: &Path) -> bool {
    matches!(
        FileKind::of_path(path),
        Some(FileKind::Rdf(_) | FileKind::Ontology)
    )
}

/// Whether a path or URI names a SPARQL file: `.rq`, `.sparql` or `.ru`, in
/// lower case.
pub(crate) fn is_sparql_name(path: &str) -> bool {
    FileKind::of(path) == Some(FileKind::Sparql)
}

/// Whether a path or URI names a settings file, `turtle-lsp.json` as
/// written, at any depth: settings, never a document the server analyses.
/// The one at the workspace top is a settings layer (for the browser's
/// server, also the one at the top of the one folder every document is in:
/// `server::layers::Documents`); the others are inert.
pub(crate) fn is_settings_name(path: &str) -> bool {
    path.rsplit(['/', '\\']).next() == Some(SETTINGS_FILE)
}

/// A SPARQL file: `.rq`, `.sparql` or `.ru`, in lower case.
pub(crate) fn is_sparql_path(path: &Path) -> bool {
    FileKind::of_path(path) == Some(FileKind::Sparql)
}

/// Files that feed `owl:imports` through a catalog: the catalog, and the
/// `.rdf` or `.owl` ontologies it may map an import to.
pub(crate) fn is_import_source(path: &Path) -> bool {
    matches!(
        FileKind::of_path(path),
        Some(FileKind::Ontology | FileKind::Catalog)
    )
}

/// A catalog ([`CATALOG_FILE`]): read by the imports, never a document.
pub(crate) fn is_catalog(path: &Path) -> bool {
    FileKind::of_path(path) == Some(FileKind::Catalog)
}

/// Whether `path` names a kind of file the server watches (any row): if it
/// was deleted, it was a file, not a folder.
pub(super) fn is_watched_file(path: &Path) -> bool {
    FileKind::of_path(path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::WATCHED_FILES;
    use crate::workspace::DocKind;

    /// The predicates as they were before the table (the RDF one under its
    /// new name), kept to check that every path keeps its kind, except
    /// `.owl` and `.rdf`, which became RDF files on purpose.
    mod before {
        use crate::syntax::Syntax;
        use std::path::Path;

        pub(crate) fn is_sparql_name(path: &str) -> bool {
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            name.rsplit_once('.')
                .is_some_and(|(_, ext)| matches!(ext, "rq" | "sparql" | "ru"))
        }

        pub(crate) fn is_rdf_file(path: &Path) -> bool {
            Syntax::from_extension(&path.to_string_lossy()).is_some()
        }

        pub(crate) fn is_import_source(path: &Path) -> bool {
            path.file_name().is_some_and(|f| f == "catalog-v001.xml")
                || path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("rdf") || e.eq_ignore_ascii_case("owl"))
        }

        pub(crate) fn is_watched_file(path: &Path) -> bool {
            is_rdf_file(path)
                || is_import_source(path)
                || is_sparql_name(&path.to_string_lossy())
                || path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        }
    }

    /// The glob of every row, as `WATCHED_FILES` writes it.
    fn glob() -> String {
        let parts: Vec<String> = ROWS
            .iter()
            .map(|row| match row.pattern {
                Pattern::Extension(ext) => format!("*.{ext}"),
                Pattern::Name(name) => name.to_string(),
            })
            .collect();
        format!("**/{{{}}}", parts.join(","))
    }

    /// The row's text in another letter case.
    fn upper(row: &Row) -> String {
        match row.pattern {
            Pattern::Extension(ext) => format!("a.{}", ext.to_ascii_uppercase()),
            Pattern::Name(name) => name.to_ascii_uppercase(),
        }
    }

    fn lower(row: &Row) -> String {
        match row.pattern {
            Pattern::Extension(ext) => format!("a.{ext}"),
            Pattern::Name(name) => name.to_string(),
        }
    }

    #[test]
    fn watched_files_is_the_glob_of_the_table() {
        assert_eq!(WATCHED_FILES, glob());
    }

    /// Changed on purpose with the `Ontology` rows: `from_extension` reads
    /// the RDF rows, `by_content` the ontology rows, and no other row is
    /// either.
    #[test]
    fn the_rdf_rows_are_what_from_extension_reads() {
        for row in ROWS {
            let rdf = match row.kind {
                FileKind::Rdf(s) => Some(s),
                _ => None,
            };
            for name in [lower(row), upper(row)] {
                for path in [
                    name.clone(),
                    format!("file:///w/{name}"),
                    format!("C:\\w\\{name}"),
                ] {
                    assert_eq!(Syntax::from_extension(&path), rdf, "{path}");
                    let content = row.kind == FileKind::Ontology;
                    assert_eq!(Syntax::by_content(&path), content, "{path}");
                }
            }
        }
    }

    #[test]
    fn every_row_keeps_its_kind_and_case_rule() {
        for row in ROWS {
            let name = lower(row);
            assert_eq!(FileKind::of(&name), Some(row.kind), "{name}");
            let other = upper(row);
            let expected = (row.case == Case::Any).then_some(row.kind);
            assert_eq!(FileKind::of(&other), expected, "{other}");
        }
    }

    /// Changed on purpose with the `Ontology` rows: their kind comes from
    /// the text.
    #[test]
    fn doc_kind_reads_the_table() {
        let xml = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>";
        for row in ROWS {
            for name in [lower(row), upper(row)] {
                let uri = format!("file:///w/{name}");
                for text in ["", xml, "{\"@id\": \"http://example.org/a\"}"] {
                    let expected = match FileKind::of(&uri) {
                        Some(FileKind::Rdf(s)) => DocKind::Rdf(s),
                        Some(FileKind::Sparql) => DocKind::Sparql,
                        Some(FileKind::Ontology) => DocKind::Rdf(Syntax::of_content(text)),
                        _ => DocKind::Rdf(Syntax::Turtle),
                    };
                    for id in [None, Some("turtle"), Some("xml"), Some("")] {
                        assert_eq!(DocKind::of(id, &uri, text), expected, "{uri} {id:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn paths_keep_the_kind_the_old_predicates_gave() {
        use FileKind::*;
        let cases: &[(&str, Option<FileKind>)] = &[
            ("a.ttl", Some(Rdf(Syntax::Turtle))),
            ("a.TTL", Some(Rdf(Syntax::Turtle))),
            ("/w/x.Turtle", Some(Rdf(Syntax::Turtle))),
            ("/w/g.trig", Some(Rdf(Syntax::TriG))),
            ("/w/a.NT", Some(Rdf(Syntax::NTriples))),
            ("/w/a.nq", Some(Rdf(Syntax::NQuads))),
            ("/w/ctx.jsonld", Some(Rdf(Syntax::JsonLd))),
            ("/w/o.ofn", Some(Rdf(Syntax::OwlFunctional))),
            ("O.OFN", Some(Rdf(Syntax::OwlFunctional))),
            ("/w/o.owx", Some(Rdf(Syntax::OwlXml))),
            ("O.OWX", Some(Rdf(Syntax::OwlXml))),
            ("/w/.ttl", Some(Rdf(Syntax::Turtle))),
            ("/w/prefixes.ttl", Some(Rdf(Syntax::Turtle))),
            ("/w/a.b.ttl", Some(Rdf(Syntax::Turtle))),
            ("a.rq", Some(Sparql)),
            ("/w/q.sparql", Some(Sparql)),
            ("/w/u.ru", Some(Sparql)),
            ("a.RQ", None),
            ("/w/q.Sparql", None),
            ("/w/u.RU", None),
            ("a.json", Some(Json)),
            ("/w/A.JSON", Some(Json)),
            ("/w/turtle-lsp.json", Some(Json)),
            ("catalog-v001.xml", Some(Catalog)),
            ("/w/.ontologies/catalog-v001.xml", Some(Catalog)),
            ("/w/Catalog-v001.xml", None),
            ("/w/catalog.xml", None),
            ("/w/x.owl", Some(Ontology)),
            ("x.OWL", Some(Ontology)),
            ("/w/x.rdf", Some(Ontology)),
            ("/w/x.Rdf", Some(Ontology)),
            ("/w/notes.txt", None),
            ("/w/x.xml", None),
            ("/w/ttl", None),
            ("/w/folder", None),
            ("/w/a.ttl.bak", None),
            ("", None),
        ];
        for &(path, kind) in cases {
            assert_eq!(FileKind::of(path), kind, "{path}");
            let p = Path::new(path);
            let ontology = kind == Some(Ontology);
            assert_eq!(is_rdf_file(p), before::is_rdf_file(p) || ontology, "{path}");
            assert_eq!(
                is_rdf_file(p),
                matches!(kind, Some(Rdf(_) | Ontology)),
                "{path}"
            );
            assert_eq!(is_catalog(p), kind == Some(Catalog), "{path}");
            assert_eq!(is_sparql_name(path), before::is_sparql_name(path), "{path}");
            assert_eq!(is_sparql_path(p), before::is_sparql_name(path), "{path}");
            assert_eq!(is_import_source(p), before::is_import_source(p), "{path}");
            assert_eq!(is_watched_file(p), before::is_watched_file(p), "{path}");
        }
    }

    #[test]
    fn a_settings_name_is_turtle_lsp_json_as_written_at_any_depth() {
        for path in [
            "turtle-lsp.json",
            "file:///w/turtle-lsp.json",
            "file:///w/sub/deeper/turtle-lsp.json",
            "C:\\w\\turtle-lsp.json",
        ] {
            assert!(is_settings_name(path), "{path}");
        }
        for path in [
            "file:///w/Turtle-LSP.json",
            "file:///w/other.json",
            "file:///w/turtle-lsp.json.bak",
            "file:///w/turtle-lsp.json/a.ttl",
            "file:///w/my-turtle-lsp.json",
        ] {
            assert!(!is_settings_name(path), "{path}");
        }
    }
}
