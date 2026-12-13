//! OEIS (<https://oeis.org>) helpers that don't do any networking, so the
//! native app and a later web version can share them. Each front end only has
//! to fetch `bfile_url(id)` as text and hand it to `parse_bfile`.
//!
//! Note for the web version: the b-file URL redirects to S3 without CORS
//! headers, so a browser can't read it directly. `json_url` does send
//! `Access-Control-Allow-Origin: *`, but only carries the first ~40 terms.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum OeisError {
    BadId(String),
    BadLine { line: usize, text: String },
    NoTerms,
}

impl fmt::Display for OeisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OeisError::BadId(s) => {
                write!(f, "{s:?} is not an OEIS id (expected something like A000045)")
            }
            OeisError::BadLine { line, text } => {
                write!(f, "b-file line {line} is not \"index value\": {text:?}")
            }
            OeisError::NoTerms => write!(f, "the sequence has no usable terms"),
        }
    }
}

impl std::error::Error for OeisError {}

/// Normalise `A45`, `a000045` or `45` to `A000045`.
pub fn normalize_id(id: &str) -> Result<String, OeisError> {
    let digits = id.trim().trim_start_matches(['A', 'a']);
    if digits.is_empty() || digits.len() > 6 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(OeisError::BadId(id.to_string()));
    }
    Ok(format!("A{:0>6}", digits))
}

/// The number part of a normalised id: `A000045` → 45.
pub fn id_number(id: &str) -> u32 {
    id[1..].parse().expect("normalised id")
}

/// The id for a number: 45 → `A000045`.
pub fn id_from_number(n: u32) -> String {
    format!("A{n:06}")
}

/// The b-file (up to thousands of terms) for a normalised id.
pub fn bfile_url(id: &str) -> String {
    format!("https://oeis.org/{id}/b{}.txt", &id[1..])
}

/// The JSON record (name, first ~40 terms, ...) for a normalised id.
pub fn json_url(id: &str) -> String {
    format!("https://oeis.org/search?q=id:{id}&fmt=json")
}

/// A sequence made ready for drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    /// The usable terms, in order.
    pub numbers: Vec<f64>,
    /// Set when the b-file had more terms that were too large for `f64`
    /// (beyond about 1.8e308); the sequence stops just before the first one.
    pub stopped_at_huge_term: bool,
    /// The sequence's short description (OEIS "name"), if it was fetched.
    pub name: Option<String>,
}

/// Parse a b-file: lines of `index value`, with `#` comments and blank lines.
///
/// CHOICE: zeros are kept (each draws a dot and resets the heading to +x), and the
/// sequence is cut short at the first term too large for `f64`.
pub fn parse_bfile(text: &str) -> Result<Sequence, OeisError> {
    let mut seq = Sequence {
        numbers: Vec::new(),
        stopped_at_huge_term: false,
        name: None,
    };
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || OeisError::BadLine { line: i + 1, text: raw.to_string() };
        let mut parts = line.split_whitespace();
        let (Some(_index), Some(value), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(bad());
        };
        let digits = value.strip_prefix('-').unwrap_or(value);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let n: f64 = value.parse().map_err(|_| bad())?;
        if !n.is_finite() {
            seq.stopped_at_huge_term = true;
            break;
        }
        seq.numbers.push(n);
    }
    if seq.numbers.is_empty() {
        return Err(OeisError::NoTerms);
    }
    Ok(seq)
}

/// Pull the short description (the first `"name"` field) out of the JSON
/// returned by `json_url`. A small hand-rolled reader, so this crate keeps
/// no dependencies; returns `None` if the field is missing or malformed.
pub fn parse_name(json: &str) -> Option<String> {
    let after_key = &json[json.find("\"name\"")? + 6..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    let mut chars = after_colon.strip_prefix('"')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' | 'b' | 'f' => {}
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let mut code = u32::from_str_radix(&hex, 16).ok()?;
                    // Surrogate pair: \uD83D\uDE00 and the like.
                    if (0xD800..0xDC00).contains(&code) {
                        let rest: String = chars.by_ref().take(6).collect();
                        let low = u32::from_str_radix(rest.strip_prefix("\\u")?, 16).ok()?;
                        code = 0x10000 + ((code - 0xD800) << 10) + (low.checked_sub(0xDC00)?);
                    }
                    out.push(char::from_u32(code)?);
                }
                c => out.push(c), // \" \\ \/
            },
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(normalize_id("A000045").unwrap(), "A000045");
        assert_eq!(normalize_id("a45").unwrap(), "A000045");
        assert_eq!(normalize_id("40").unwrap(), "A000040");
        assert!(normalize_id("B12").is_err());
        assert!(normalize_id("A1234567").is_err());
        assert_eq!(bfile_url("A000045"), "https://oeis.org/A000045/b000045.txt");
        assert_eq!(id_number("A000045"), 45);
        assert_eq!(id_from_number(45), "A000045");
    }

    #[test]
    fn bfile_skips_comments_keeps_zeros() {
        let s = parse_bfile("# Fibonacci\n0 0\n1 1\n\n2 1\n3 2\n4 -3\n").unwrap();
        assert_eq!(s.numbers, vec![0.0, 1.0, 1.0, 2.0, -3.0]);
        assert!(!s.stopped_at_huge_term);
    }

    #[test]
    fn bfile_stops_at_huge_terms() {
        let huge = "9".repeat(400);
        let s = parse_bfile(&format!("1 5\n2 {huge}\n3 7\n")).unwrap();
        assert_eq!(s.numbers, vec![5.0]);
        assert!(s.stopped_at_huge_term);
    }

    #[test]
    fn name_from_json() {
        let json = r#"[ { "number": 45, "id": "M0692", "data": "0,1,1",
            "name": "Fibonacci numbers: F(n) = F(n-1) + F(n-2) with \"F(0) = 0\" \u00e9 \ud83d\ude00.",
            "comment": ["x"] } ]"#;
        assert_eq!(
            parse_name(json).unwrap(),
            "Fibonacci numbers: F(n) = F(n-1) + F(n-2) with \"F(0) = 0\" é 😀."
        );
        assert_eq!(parse_name("[]"), None);
        assert_eq!(parse_name(r#"{"name": "unterminated"#), None);
    }

    #[test]
    fn bfile_rejects_junk() {
        assert!(matches!(parse_bfile("1 2\n<html>\n"), Err(OeisError::BadLine { line: 2, .. })));
        assert_eq!(parse_bfile("# nothing\n"), Err(OeisError::NoTerms));
    }
}
