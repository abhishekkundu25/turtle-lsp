//! The diagnostic codes: every code turtle-lsp reports, with its one-line
//! description, whether it is on by default, and the address of its page on
//! the site. `check --select` and `--ignore`, `codes` and `explain`, the
//! SARIF rules, the browser engine's `codes` operation and each diagnostic's
//! `codeDescription` ([`describe`], which the composer calls) read this one
//! table.

use crate::settings::Settings;
use lsp_types::{CodeDescription, Diagnostic, NumberOrString, Uri};
use rustc_hash::FxHashMap;
use std::sync::LazyLock;

/// The site's address. A code's page is below it, at `codes/<code>/`.
pub const SITE: &str = "https://abhishekkundu25.github.io/turtle-lsp/";

/// The codes turtle-lsp reports, each with a one-line description: what
/// `--select` and `--ignore` accept, the SARIF rules, and the code pages.
pub const CODES: &[(&str, &str)] = &[
    ("syntax", "Syntax error"),
    ("undeclared-prefix", "A prefix is used but not declared"),
    ("unused-prefix", "A declared prefix is never used"),
    ("duplicate-prefix", "A prefix is declared more than once"),
    (
        "redefined-prefix",
        "A prefix is declared again with another namespace",
    ),
    (
        "unknown-term",
        "A term is not defined in its well-known vocabulary",
    ),
    (
        "deprecated-term",
        "A term is deprecated in its vocabulary or in the workspace",
    ),
    (
        "undescribed-term",
        "A term is not described anywhere in the workspace",
    ),
    ("invalid-literal", "A literal is not valid for its datatype"),
    (
        "duplicate-label",
        "Two terms in the workspace have the same label",
    ),
    ("label-whitespace", "A label starts or ends with whitespace"),
    (
        "multiple-labels",
        "A term has more than one label in one language",
    ),
    ("missing-label", "A term has no label (off by default)"),
    (
        "missing-definition",
        "A term has no definition (off by default)",
    ),
    (
        "multiple-definitions",
        "A term has more than one definition in one language (off by default)",
    ),
    (
        "duplicate-definition",
        "Two terms have the same definition (off by default)",
    ),
    (
        "lowercase-definition",
        "A definition starts with a lowercase letter (off by default)",
    ),
    (
        "missing-ontology-title",
        "An ontology header has no title (off by default)",
    ),
    (
        "missing-ontology-description",
        "An ontology header has no description (off by default)",
    ),
    (
        "missing-ontology-license",
        "An ontology header has no licence (off by default)",
    ),
    (
        "unresolved-import",
        "An owl:imports target could not be loaded",
    ),
    (
        "import-truncated",
        "An owl:imports target has an error: what it breaks is not loaded",
    ),
    (
        "unbound-projection",
        "A projected SPARQL variable is never bound",
    ),
    ("json-syntax", "The JSON is malformed"),
    ("json-lone-surrogate", "A JSON string has a lone surrogate"),
    ("json-duplicate-key", "A JSON object repeats a key"),
    (
        "jsonld-context",
        "A JSON-LD context is invalid or could not be loaded",
    ),
    (
        "jsonld-undefined-term",
        "A JSON-LD key is not defined in the context",
    ),
    (
        "jsonld-undefined-prefix",
        "A JSON-LD value uses a prefix the context does not define",
    ),
    ("invalid-iri", "A JSON-LD IRI is not valid"),
    (
        "invalid-language-tag",
        "A JSON-LD language tag is not valid",
    ),
    (
        "xml-syntax",
        "The XML is malformed, or asks more of the reader than it allows",
    ),
    ("rdfxml-syntax", "The XML is not valid RDF/XML"),
    (
        "ofn-syntax",
        "The OWL Functional syntax is malformed, or breaks a rule of the OWL 2 structural specification; a warning for a form read as OWL API reads it (an rdf:PlainLiteral with no @)",
    ),
    (
        "owx-syntax",
        "The OWL/XML is malformed, or breaks a rule of the OWL 2 XML Serialization or the structural specification; a warning for a relative IRI OWL API reads otherwise, or a form read as OWL API reads it (an rdf:PlainLiteral with no @)",
    ),
    (
        "unsupported-syntax",
        "The file is in an OWL syntax that is not read (Manchester): an error when an import is read from it, else a warning",
    ),
    (
        "shacl-violation",
        "The data does not conform to a SHACL shape",
    ),
    ("shacl-skipped", "SHACL validation was skipped"),
    (
        "shacl-sparql-timeout",
        "A SHACL-SPARQL query ran out of time",
    ),
    (
        "shacl-failure",
        "A shape or query could not be validated to the end",
    ),
    ("shacl-invalid-path", "A shape was skipped for its sh:path"),
    (
        "shacl-missing-path",
        "A SHACL property shape has no sh:path",
    ),
    (
        "shacl-unknown-class",
        "A SHACL shape names a class that is not described",
    ),
    (
        "shacl-bad-datatype",
        "A SHACL shape names an unknown datatype",
    ),
    (
        "shacl-dangling-shape",
        "A SHACL shape is referenced but not defined",
    ),
    (
        "shacl-misplaced",
        "A SHACL term is used where it does not belong",
    ),
    ("shacl-count-conflict", "SHACL cardinalities that conflict"),
    (
        "shacl-sparql-syntax",
        "A SHACL-SPARQL query has a syntax error",
    ),
    (
        "shacl-sparql-prefix",
        "A SHACL-SPARQL query uses a prefix it does not declare",
    ),
    (
        "shacl-sparql-unsupported",
        "A SHACL-SPARQL feature is not supported",
    ),
    ("internal-error", "The analysis of the file failed"),
    (IO_CODE, "The file could not be read"),
    (ENCODING_CODE, "The file is not valid UTF-8"),
];

/// A file that could not be read (`check` reports it; exit 2).
pub(crate) const IO_CODE: &str = "io";
/// A file that is not UTF-8 (`check` reports it; exit 2).
pub(crate) const ENCODING_CODE: &str = "encoding";

/// The address of `code`'s page, or None for a code not in [`CODES`].
pub fn href(code: &str) -> Option<String> {
    is_known(code).then(|| format!("{SITE}codes/{code}/"))
}

/// Whether `code` is in [`CODES`].
pub(crate) fn is_known(code: &str) -> bool {
    CODES.iter().any(|(c, _)| *c == code)
}

/// Whether `code` is reported unless a setting turns it off. Only the
/// opt-in checks are off by default, and `lint.enable` turns those on.
pub fn on_by_default(code: &str) -> bool {
    Settings::default().lint_on(code)
}

/// Each code's page address, parsed once: [`describe`] runs on every
/// diagnostic the composer returns.
static PAGES: LazyLock<FxHashMap<&'static str, Uri>> = LazyLock::new(|| {
    CODES
        .iter()
        .filter_map(|(c, _)| Some((*c, href(c)?.parse().ok()?)))
        .collect()
});

/// Sets `d`'s `codeDescription` to its code's page, when its code is in
/// [`CODES`]; a diagnostic without one (a reasoning rule's code, or none)
/// is left as it is.
pub(crate) fn describe(d: &mut Diagnostic) {
    let Some(NumberOrString::String(code)) = &d.code else {
        return;
    };
    if let Some(href) = PAGES.get(code.as_str()) {
        d.code_description = Some(CodeDescription { href: href.clone() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_has_one_page_below_the_site() {
        assert!(SITE.starts_with("https://") && SITE.ends_with('/'));
        assert_eq!(
            PAGES.len(),
            CODES.len(),
            "a code is listed twice or its address does not parse"
        );
        assert_eq!(
            href("undeclared-prefix").as_deref(),
            Some("https://abhishekkundu25.github.io/turtle-lsp/codes/undeclared-prefix/")
        );
        assert_eq!(href("turbowl/cax-dw"), None);
    }

    #[test]
    fn describe_links_a_known_code_and_leaves_the_others() {
        let with = |code: Option<&str>| {
            let mut d = Diagnostic {
                code: code.map(|c| NumberOrString::String(c.into())),
                ..Default::default()
            };
            describe(&mut d);
            d.code_description.map(|c| c.href.as_str().to_string())
        };
        assert_eq!(with(Some("syntax")), href("syntax"));
        assert_eq!(with(Some("turbowl/cax-dw")), None);
        assert_eq!(with(None), None);
    }
}
