//! Turtle strings: the four delimiters ([`Quote`]), the value of a string
//! token ([`value`]), text written for a delimiter ([`escape`], [`quoted`]),
//! and the map between a string's value offsets and its raw offsets
//! ([`StringMap`]). Everything that reads or writes the inside of a Turtle
//! string goes through here.

/// The delimiter of a Turtle string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Quote {
    /// `"…"`
    Double,
    /// `'…'`
    Single,
    /// `"""…"""`
    LongDouble,
    /// `'''…'''`
    LongSingle,
}

impl Quote {
    /// The delimiter `token` opens with (`"` for a token that opens with no
    /// quote).
    pub(crate) fn of(token: &str) -> Quote {
        match token.as_bytes() {
            [b'\'', b'\'', b'\'', ..] => Quote::LongSingle,
            [b'\'', ..] => Quote::Single,
            [b'"', b'"', b'"', ..] => Quote::LongDouble,
            _ => Quote::Double,
        }
    }

    /// The length of the delimiter: 1 or 3.
    pub(crate) fn width(self) -> usize {
        if self.is_long() { 3 } else { 1 }
    }

    fn is_long(self) -> bool {
        matches!(self, Quote::LongDouble | Quote::LongSingle)
    }

    fn char(self) -> char {
        match self {
            Quote::Double | Quote::LongDouble => '"',
            Quote::Single | Quote::LongSingle => '\'',
        }
    }
}

/// Lexical value of a string token (quotes stripped, escapes decoded).
pub(crate) fn value(token: &str) -> String {
    let q = Quote::of(token);
    let w = q.width();
    let body = token.get(w..).unwrap_or("");
    // The closing delimiter is the last one: in a long string, extra quotes
    // before it belong to the content.
    let inner = body.strip_suffix(&token[..w]).unwrap_or(body);
    let mut out = String::with_capacity(inner.len());
    let mut rest = inner;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let (n, c) = escape_at(&rest[i..]);
        out.extend(c);
        rest = &rest[i + n..];
    }
    out.push_str(rest);
    out
}

/// The escape `s` starts with (`s` starts with a backslash): its length in
/// `s`, and the character it stands for (`None` for a malformed `\u` or
/// `\U`, or a backslash that ends `s`).
fn escape_at(s: &str) -> (usize, Option<char>) {
    let mut chars = s[1..].chars();
    match chars.next() {
        None => (1, None),
        Some(u @ ('u' | 'U')) => {
            let n = if u == 'u' { 4 } else { 8 };
            let hex: usize = s[2..].chars().take(n).map(char::len_utf8).sum();
            let c = u32::from_str_radix(&s[2..2 + hex], 16)
                .ok()
                .and_then(char::from_u32);
            (2 + hex, c)
        }
        Some(c) => (
            1 + c.len_utf8(),
            Some(match c {
                't' => '\t',
                'b' => '\u{8}',
                'n' => '\n',
                'r' => '\r',
                'f' => '\u{c}',
                other => other,
            }),
        ),
    }
}

/// `text` written to go between `quote`s: the backslash and the
/// delimiter's quote escaped in all four; in a short string also line
/// breaks, tabs and the other control characters, which a long string keeps.
pub(crate) fn escape(text: &str, quote: Quote) -> String {
    use std::fmt::Write;
    let q = quote.char();
    let long = quote.is_long();
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if long || !c.is_ascii_control() => out.push(c),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
        }
    }
    out
}

/// `text` as a double-quoted Turtle (and SPARQL) string.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", escape(text, Quote::Double))
}

/// A language tag as Turtle writes it after a string: `prefix`, `base` and
/// `version` in capitals, since `"x"@prefix` lexes as a directive. The
/// parser lowercases a tag, so `"x"@PREFIX` reads back as the same literal.
pub(crate) fn turtle_lang(tag: &str) -> std::borrow::Cow<'_, str> {
    if matches!(tag, "prefix" | "base" | "version") {
        tag.to_ascii_uppercase().into()
    } else {
        tag.into()
    }
}

/// A literal as Turtle (and SPARQL) writes it: the integers, decimals and
/// booleans that Turtle reads back with their datatype bare, a string
/// quoted, a language tag after it, any other datatype written by
/// `name_datatype`.
pub(crate) fn literal(
    value: &str,
    datatype: &str,
    lang: Option<&str>,
    dir: Option<&str>,
    name_datatype: &mut dyn FnMut(&str) -> String,
) -> String {
    let quoted = quoted(value);
    if let Some(lang) = lang {
        return match dir {
            Some(d) => format!("{quoted}@{lang}--{d}"),
            None => format!("{quoted}@{}", turtle_lang(lang)),
        };
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let unsigned = value.strip_prefix(['+', '-']).unwrap_or(value);
    let bare = match datatype.strip_prefix(super::XSD).unwrap_or("") {
        "string" => return quoted,
        "boolean" => matches!(value, "true" | "false"),
        "integer" => digits(unsigned),
        "decimal" => unsigned
            .split_once('.')
            .is_some_and(|(i, f)| (i.is_empty() || digits(i)) && digits(f)),
        _ => false,
    };
    if bare {
        value.to_owned()
    } else {
        format!("{quoted}^^{}", name_datatype(datatype))
    }
}

/// The map between the offsets of a string's value and those of its raw
/// text (after the opening delimiter). An offset inside an escape has no
/// counterpart.
#[derive(Debug)]
pub(crate) struct StringMap {
    /// The value's length in bytes.
    len: usize,
    /// The escapes, in order (none in the common case: then an offset is
    /// the same in both).
    escapes: Vec<Escape>,
}

/// One escape: where it starts in the raw text and in the value, and its
/// length in each.
#[derive(Clone, Copy, Debug)]
struct Escape {
    raw: usize,
    val: usize,
    raw_len: usize,
    val_len: usize,
}

impl StringMap {
    /// The map of `raw` (the text after the opening delimiter, to the end of
    /// the token or beyond) to `value`. `None` when `raw` does not start
    /// with an encoding of `value`.
    pub(crate) fn new(raw: &str, value: &str) -> Option<StringMap> {
        let len = value.len();
        if !value.contains('\\') && raw.as_bytes().starts_with(value.as_bytes()) {
            return Some(StringMap {
                len,
                escapes: Vec::new(),
            });
        }
        let (rb, vb) = (raw.as_bytes(), value.as_bytes());
        let (mut r, mut d) = (0, 0);
        let mut escapes = Vec::new();
        while d < len {
            let b = *rb.get(r)?;
            if b != b'\\' {
                if vb[d] != b {
                    return None;
                }
                r += 1;
                d += 1;
                continue;
            }
            let (raw_len, c) = escape_at(&raw[r..]);
            let mut buf = [0; 4];
            let c = c?.encode_utf8(&mut buf);
            if vb.get(d..d + c.len())? != c.as_bytes() {
                return None;
            }
            escapes.push(Escape {
                raw: r,
                val: d,
                raw_len,
                val_len: c.len(),
            });
            r += raw_len;
            d += c.len();
        }
        Some(StringMap { len, escapes })
    }

    /// The raw offset of value offset `v`.
    pub(crate) fn raw(&self, v: usize) -> Option<usize> {
        if v > self.len {
            return None;
        }
        let i = self.escapes.partition_point(|e| e.val <= v);
        let Some(e) = i.checked_sub(1).map(|i| self.escapes[i]) else {
            return Some(v);
        };
        match v - e.val {
            0 => Some(e.raw),
            n if n < e.val_len => None,
            n => Some(e.raw + e.raw_len + n - e.val_len),
        }
    }

    /// The value offset of raw offset `r`, when it is not inside an escape
    /// or past the value.
    pub(crate) fn value(&self, r: usize) -> Option<usize> {
        let i = self.escapes.partition_point(|e| e.raw <= r);
        let v = match i.checked_sub(1).map(|i| self.escapes[i]) {
            None => r,
            Some(e) => match r - e.raw {
                0 => e.val,
                n if n < e.raw_len => return None,
                n => e.val + e.val_len + n - e.raw_len,
            },
        };
        (v <= self.len).then_some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUOTES: [Quote; 4] = [
        Quote::Double,
        Quote::Single,
        Quote::LongDouble,
        Quote::LongSingle,
    ];

    fn token(text: &str, q: Quote) -> String {
        let d = q.char().to_string().repeat(q.width());
        format!("{d}{}{d}", escape(text, q))
    }

    #[test]
    fn string_values() {
        assert_eq!(value("\"a\\nb\""), "a\nb");
        assert_eq!(value("'''x''y'''"), "x''y");
        assert_eq!(value("\"\\u00e9\""), "é");
        assert_eq!(value("\"\"\"a\"\"\"\""), "a\"");
        assert_eq!(value("\"\""), "");
        assert_eq!(value("''''''"), "");
    }

    #[test]
    fn quote_of_reads_the_opening_delimiter() {
        assert_eq!(Quote::of("\"a\""), Quote::Double);
        assert_eq!(Quote::of("'a'"), Quote::Single);
        assert_eq!(Quote::of("\"\"\"a\"\"\""), Quote::LongDouble);
        assert_eq!(Quote::of("'''a'''"), Quote::LongSingle);
        assert_eq!(Quote::of("\"\""), Quote::Double);
    }

    #[test]
    fn escape_then_value_is_the_identity() {
        let texts = [
            "",
            "plain",
            "say \"hi\"",
            "it's",
            "a\\b",
            "\\",
            "\"",
            "'",
            "\"\"\"",
            "'''",
            "ends with \"",
            "ends with '",
            "line\nbreak",
            "cr\r\nlf",
            "\r",
            "tab\tbell\u{7}del\u{7f}",
            "é \u{1F600} \\u00e9",
            "\"'\\\n\r\"\"'''\\\\",
        ];
        for q in QUOTES {
            for t in texts {
                let tok = token(t, q);
                assert_eq!(value(&tok), t, "{q:?} {tok:?}");
                let lexed = crate::syntax::lexer::tokenize(&tok);
                assert_eq!(lexed.len(), 1, "{q:?} {tok:?}: {lexed:?}");
                assert!(lexed[0].error().is_none(), "{q:?} {tok:?}");
                assert_eq!(lexed[0].end as usize, tok.len(), "{q:?} {tok:?}");
                if !q.is_long() {
                    assert!(!tok.contains(['\n', '\r']), "{q:?} {tok:?}");
                }
            }
        }
    }

    #[test]
    fn quoted_is_a_double_quoted_string() {
        assert_eq!(
            quoted("a\"b\\c\nd\te\u{1}"),
            "\"a\\\"b\\\\c\\nd\\te\\u0001\""
        );
    }

    #[test]
    fn string_map_round_trips() {
        for raw in [
            "plain text\"",
            "a\\nb\\\"c\\u00e9d\\U0001F600e\\\\\"@en",
            "\\t\\t",
            "é\\\"é\"",
        ] {
            let tok = format!("\"{raw}");
            let end = crate::syntax::lexer::tokenize(&tok)[0].end as usize;
            let v = value(&tok[..end]);
            let map = StringMap::new(raw, &v).unwrap();
            let mut hits = 0;
            for d in (0..=v.len()).filter(|&d| v.is_char_boundary(d)) {
                let Some(r) = map.raw(d) else { continue };
                hits += 1;
                assert_eq!(map.value(r), Some(d), "{raw:?} {d}");
                // The raw text before `r` is the value before `d`.
                assert_eq!(value(&format!("\"{}\"", &raw[..r])), &v[..d], "{raw:?} {d}");
            }
            assert!(hits > 0);
            for r in 0..raw.len() {
                if let Some(d) = map.value(r) {
                    assert_eq!(map.raw(d), Some(r), "{raw:?} {r}");
                }
            }
        }
    }

    #[test]
    fn string_map_has_no_offset_inside_an_escape() {
        let map = StringMap::new("a\\u00e9b\"", "aéb").unwrap();
        assert_eq!(map.raw(1), Some(1));
        assert_eq!(map.raw(2), None);
        assert_eq!(map.raw(3), Some(7));
        assert_eq!(map.raw(4), Some(8));
        assert_eq!(map.raw(5), None);
        assert_eq!(map.value(3), None);
        assert_eq!(map.value(7), Some(3));
        assert_eq!(map.value(9), None);
    }

    #[test]
    fn string_map_refuses_text_that_does_not_encode_the_value() {
        assert!(StringMap::new("42", "x").is_none());
        assert!(StringMap::new("a\\nb\"", "a b").is_none());
        assert!(StringMap::new("ab", "abc").is_none());
    }

    #[test]
    fn literals_are_written_as_turtle() {
        let x = |l: &str| format!("{}{l}", crate::syntax::XSD);
        let t = |value: &str, dt: &str, lang| {
            literal(value, &x(dt), lang, None, &mut |d| {
                d.replace(crate::syntax::XSD, "xsd:")
            })
        };
        assert_eq!(t("a \"b\"\n", "string", None), r#""a \"b\"\n""#);
        assert_eq!(t("Mill", "langString", Some("en")), r#""Mill"@en"#);
        assert_eq!(t("-12", "integer", None), "-12");
        assert_eq!(t("1.5", "decimal", None), "1.5");
        assert_eq!(t("+.5", "decimal", None), "+.5");
        assert_eq!(t("1", "decimal", None), r#""1"^^xsd:decimal"#);
        assert_eq!(t("true", "boolean", None), "true");
        assert_eq!(t("1", "boolean", None), r#""1"^^xsd:boolean"#);
        assert_eq!(t("1e3", "double", None), r#""1e3"^^xsd:double"#);
        assert_eq!(t("x", "langString", Some("base")), r#""x"@BASE"#);
    }

    /// The class of A1/S7/S7-10 and B1/S7/B1-S7-4: a literal written by
    /// [`literal`] reads back as the same literal, whatever its lexical
    /// form, script or characters.
    #[test]
    fn a_written_literal_reads_back_as_itself() {
        use crate::syntax::{Node, PrefixMap, Syntax, XSD, parse};
        let x = |l: &str| format!("{XSD}{l}");
        let dts = ["integer", "decimal", "double", "boolean", "string", "date"];
        let forms = [
            "1", "+1", "-0", "007", "1.", ".5", "+.5", "-.5", "1.50", "1e3", "1E-3", "INF", "NaN",
            "true", "false", "1", "0", "TRUE", " 1", "1 ", "",
        ];
        let mut cases: Vec<(String, String, Option<&str>, Option<&str>)> = Vec::new();
        for dt in dts {
            for f in forms {
                cases.push((f.to_string(), x(dt), None, None));
            }
        }
        for text in [
            "กำลัง",
            "हिन्दी",
            "e\u{301}",
            "tab\tline\nret\r\u{8}\u{c}\u{1}\u{7f}",
            "a \"quote\" and \\ back",
            "'single'",
            "",
        ] {
            cases.push((text.to_string(), x("string"), None, None));
            cases.push((text.to_string(), x("langString"), Some("th"), None));
            cases.push((text.to_string(), x("custom"), None, None));
        }
        let rdf_dir = "http://www.w3.org/1999/02/22-rdf-syntax-ns#dirLangString";
        cases.push(("مرحبا".into(), rdf_dir.into(), Some("ar"), Some("rtl")));
        cases.push(("x".into(), x("langString"), Some("prefix"), None));
        for (value, dt, lang, dir) in cases {
            let written = literal(&value, &dt, lang, dir, &mut |d| format!("<{d}>"));
            let text = format!("<http://e/s> <http://e/p> {written} .\n");
            let p = parse(&text, &PrefixMap::default(), Syntax::Turtle);
            assert!(p.errors.is_empty(), "{written}: {:?}", p.errors);
            let Node::Literal {
                value: v,
                datatype: d,
                lang: l,
                dir: r,
            } = &p.triples[0].o
            else {
                panic!("{written}: {:?}", p.triples[0].o);
            };
            assert_eq!(&**v, value, "{written}");
            assert_eq!(l.as_deref(), lang, "{written}");
            assert_eq!(r.map(|r| r.as_str()), dir, "{written}");
            if lang.is_none() {
                assert_eq!(d.as_str(), dt, "{written}");
            }
        }
    }
}
