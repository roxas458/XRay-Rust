use std::collections::BTreeMap;
use std::path::Path;

pub type Sections = BTreeMap<String, BTreeMap<String, String>>;

/// Minimal LTX subset: section headers, key/value entries and full-line comments.
/// Includes, inheritance and legacy encodings are intentionally unsupported.
pub fn parse_ltx(input: &str) -> Result<Sections, String> {
    let mut result = Sections::new();
    let mut current = String::new();
    for (i, raw) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = raw.trim();
        let error = |message: &str| format!("line {}: {}", i + 1, message);
        if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        if line.starts_with('#') {
            return Err(error("directives not supported yet"));
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let name = name.trim();
            if name.is_empty() {
                return Err(error("empty section"));
            }
            current = name.to_owned();
            result.entry(current.clone()).or_default();
        } else if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            if key.is_empty() {
                return Err(error("empty key"));
            }
            result.entry(current.clone()).or_default().insert(key.to_owned(), value.trim().to_owned());
        } else {
            return Err(error("unsupported syntax"));
        }
    }
    Ok(result)
}

/// Reports layout markers; does not establish version or asset compatibility.
pub fn probe(root: &Path) -> Vec<(&'static str, bool)> {
    vec![
        ("fsgame.ltx", root.join("fsgame.ltx").is_file()),
        ("gamedata", root.join("gamedata").is_dir()),
        ("resources", root.join("resources").is_dir()),
        ("db", root.join("db").is_dir()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simple_ltx() {
        let sections = parse_ltx("; comment\n[demo]\nname = test\nvalue = 42\n").unwrap();
        assert_eq!(sections["demo"]["value"], "42");
    }
    #[test]
    fn directives_rejected() {
        assert!(parse_ltx("#include x").is_err());
    }
    #[test]
    fn malformed_rejected() {
        assert!(parse_ltx("[bad").is_err());
    }
    #[test]
    fn empty_input() {
        assert!(parse_ltx("").unwrap().is_empty());
    }
}
