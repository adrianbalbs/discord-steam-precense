//! A small parser for VDF (Valve KeyValues) files, as used by Steam for
//! `libraryfolders.vdf` and `appmanifest_*.acf` files.

use anyhow::{Result, anyhow};
use std::collections::BTreeMap;

/// A parsed value from a VDF (Valve KeyValues) file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Str(String),
    Map(BTreeMap<String, VdfValue>),
    Array(Vec<VdfValue>),
}

impl VdfValue {
    /// Looks up `key` if this value is a map.
    pub fn get(&self, key: &str) -> Option<&VdfValue> {
        self.as_map()?.get(key)
    }

    /// The inner map, if this value is one.
    pub fn as_map(&self) -> Option<&BTreeMap<String, VdfValue>> {
        match self {
            VdfValue::Map(map) => Some(map),
            _ => None,
        }
    }

    /// The inner string, if this value is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            VdfValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Recursive descent parser for VDF (Valve KeyValues) documents.
///
/// Handles nested `{ ... }` blocks, `[ ... ]` arrays, quoted strings with
/// `\"` and `\\` escapes, and values placed on a line of their own. Unquoted
/// tokens are accepted for legacy compatibility.
struct VdfParser {
    chars: Vec<char>,
    pos: usize,
}

impl VdfParser {
    fn new(input: &str) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
        }
    }

    fn skip_whitespace(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| c.is_whitespace()) {
            self.pos += 1;
        }
    }

    /// The next non-whitespace character, without consuming anything.
    fn peek(&mut self) -> Option<char> {
        self.skip_whitespace();
        self.chars.get(self.pos).copied()
    }

    /// Parses a quoted string (with escape handling) or a bare unquoted token.
    fn parse_string(&mut self) -> Option<String> {
        self.skip_whitespace();
        match self.chars.get(self.pos)? {
            '"' => {
                self.pos += 1;
                let mut out = String::new();
                while let Some(&c) = self.chars.get(self.pos) {
                    self.pos += 1;
                    match c {
                        '"' => return Some(out),
                        '\\' => {
                            // Escape sequences: \n, \t, and literal \" or \\
                            if let Some(&escaped) = self.chars.get(self.pos) {
                                self.pos += 1;
                                out.push(match escaped {
                                    'n' => '\n',
                                    't' => '\t',
                                    other => other,
                                });
                            }
                        }
                        other => out.push(other),
                    }
                }
                None // unterminated string
            }
            // Legacy unquoted token
            c if c.is_alphanumeric() || *c == '_' => {
                let start = self.pos;
                while self
                    .chars
                    .get(self.pos)
                    .is_some_and(|c| c.is_alphanumeric() || *c == '_')
                {
                    self.pos += 1;
                }
                Some(self.chars[start..self.pos].iter().collect())
            }
            _ => None,
        }
    }

    /// Parses the inside of a `{ ... }` block (up to and including `}`).
    fn parse_map_body(&mut self) -> Option<BTreeMap<String, VdfValue>> {
        let mut map = BTreeMap::new();
        while self.peek()? != '}' {
            let key = self.parse_string()?;
            let value = self.parse_value()?;
            map.insert(key, value);
        }
        self.pos += 1; // consume the closing brace
        Some(map)
    }

    fn parse_value(&mut self) -> Option<VdfValue> {
        match self.peek()? {
            '{' => {
                self.pos += 1;
                Some(VdfValue::Map(self.parse_map_body()?))
            }
            '[' => {
                self.pos += 1;
                let mut array = Vec::new();
                while self.peek()? != ']' {
                    array.push(self.parse_value()?);
                }
                self.pos += 1; // consume the closing bracket
                Some(VdfValue::Array(array))
            }
            // A stray closing delimiter where a value was expected
            '}' | ']' => None,
            _ => {
                let first = self.parse_string()?;
                // A bare key followed by a block, e.g. `"AppState" { ... }`
                if self.peek() == Some('{') {
                    self.pos += 1;
                    let mut map = BTreeMap::new();
                    map.insert(first, VdfValue::Map(self.parse_map_body()?));
                    Some(VdfValue::Map(map))
                } else {
                    Some(VdfValue::Str(first))
                }
            }
        }
    }
}

/// Parses a whole VDF document. Steam files are a single top-level block
/// (e.g. `"AppState" { ... }`), so the result is that outer map.
pub fn parse_vdf(input: &str) -> Result<VdfValue> {
    let mut parser = VdfParser::new(input);
    let value = parser
        .parse_value()
        .ok_or_else(|| anyhow!("malformed VDF: unexpected end of input"))?;
    parser.skip_whitespace();
    if parser.pos != parser.chars.len() {
        return Err(anyhow!("malformed VDF: trailing content"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed copy of a real libraryfolders.vdf with two libraries.
    const LIBRARY_FOLDERS: &str = r#""libraryfolders"
{
	"0"
	{
		"path"		"/home/adrianb/.local/share/Steam"
		"label"		""
		"contentid"		"9023097364840390667"
		"apps"
		{
			"1113000"		"11249505325"
			"1144200"		"52447850487"
		}
	}
	"1"
	{
		"path"		"/mnt/backup/SteamLibrary"
		"apps"
		{
		}
	}
}
"#;

    /// Trimmed copy of a real appmanifest_1113000.acf (Persona 4 Golden).
    const APPMANIFEST: &str = r#""AppState"
{
	"appid"		"1113000"
	"Universe"		"1"
	"name"		"Persona 4 Golden"
	"StateFlags"		"4"
	"installdir"		"Persona 4 Golden"
	"InstalledDepots"
	{
		"1113001"
		{
			"manifest"		"4737529339202475845"
			"size"		"11150616134"
		}
	}
}
"#;

    fn paths_in(vdf: &str) -> Vec<String> {
        let tree = parse_vdf(vdf).unwrap();
        tree.get("libraryfolders")
            .expect("libraryfolders block")
            .as_map()
            .expect("libraryfolders map")
            .values()
            .filter_map(|entry| entry.get("path").and_then(|p| p.as_str()))
            .map(String::from)
            .collect()
    }

    #[test]
    fn parses_real_libraryfolders() {
        assert_eq!(
            paths_in(LIBRARY_FOLDERS),
            vec![
                "/home/adrianb/.local/share/Steam".to_string(),
                "/mnt/backup/SteamLibrary".to_string(),
            ]
        );
    }

    #[test]
    fn parses_real_appmanifest_name() {
        let tree = parse_vdf(APPMANIFEST).unwrap();
        assert_eq!(
            tree.get("AppState")
                .and_then(|s| s.get("name"))
                .and_then(|n| n.as_str()),
            Some("Persona 4 Golden")
        );
    }

    #[test]
    fn nested_key_named_name_does_not_shadow_top_level() {
        let vdf = r#""AppState"
{
	"name"		"Real Game"
	"config"
	{
		"name"		"decoy"
	}
}
"#;
        let tree = parse_vdf(vdf).unwrap();
        assert_eq!(
            tree.get("AppState")
                .and_then(|s| s.get("name"))
                .and_then(|n| n.as_str()),
            Some("Real Game")
        );
    }

    #[test]
    fn value_on_its_own_line() {
        let vdf = r#""AppState"
{
	"name"
	"Split Line Game"
}
"#;
        let tree = parse_vdf(vdf).unwrap();
        assert_eq!(
            tree.get("AppState")
                .and_then(|s| s.get("name"))
                .and_then(|n| n.as_str()),
            Some("Split Line Game")
        );
    }

    #[test]
    fn empty_string_value() {
        let tree = parse_vdf(LIBRARY_FOLDERS).unwrap();
        let label = tree
            .get("libraryfolders")
            .unwrap()
            .as_map()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .get("label");
        assert_eq!(label.and_then(|l| l.as_str()), Some(""));
    }

    #[test]
    fn escape_sequences_in_strings() {
        let vdf = r#""AppState"
{
	"installdir"		"C:\\Games\\\"Vault"
}
"#;
        let tree = parse_vdf(vdf).unwrap();
        assert_eq!(
            tree.get("AppState")
                .and_then(|s| s.get("installdir"))
                .and_then(|n| n.as_str()),
            Some("C:\\Games\\\"Vault")
        );
    }

    #[test]
    fn parses_arrays() {
        let vdf = r#""AppState"
{
	"Aliases"		[ "one" "two" ]
}
"#;
        let tree = parse_vdf(vdf).unwrap();
        match tree.get("AppState").and_then(|s| s.get("Aliases")) {
            Some(VdfValue::Array(items)) => {
                let items: Vec<&str> = items.iter().filter_map(|i| i.as_str()).collect();
                assert_eq!(items, vec!["one", "two"]);
            }
            other => panic!("expected an array, got {other:?}"),
        }
    }

    #[test]
    fn malformed_vdf_is_an_error() {
        assert!(parse_vdf("\"AppState\" { \"name\" \"oops\"").is_err());
        assert!(parse_vdf("").is_err());
    }
}

