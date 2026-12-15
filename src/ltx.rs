use std::collections::{BTreeMap, BTreeSet};

pub type Sections = BTreeMap<String, BTreeMap<String, String>>;
type Values = BTreeMap<String, String>;
const MAX_INPUT: usize = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_EXPANDED_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
struct Section {
    parents: Vec<String>,
    values: Values,
}

pub fn decode(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_INPUT {
        return Err("LTX exceeds input limit".into());
    }
    if let Some(bom) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8(bom.to_vec()).map_err(|_| "invalid UTF-8 after BOM".into());
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_owned());
    }
    const SPECIAL: [char; 64] = [
        'Ђ','Ѓ','‚','ѓ','„','…','†','‡','€','‰','Љ','‹','Њ','Ќ','Ћ','Џ',
        'ђ','‘','’','“','”','•','–','—','\u{fffd}','™','љ','›','њ','ќ','ћ','џ',
        '\u{a0}','Ў','ў','Ј','¤','Ґ','¦','§','Ё','©','Є','«','¬','\u{ad}','®','Ї',
        '°','±','І','і','ґ','µ','¶','·','ё','№','є','»','ј','Ѕ','ѕ','ї',
    ];
    let mut result = String::new();
    for &b in bytes {
        let c = match b {
            0..=127 => b as char,
            0x98 => return Err("undefined Windows-1251 byte 0x98".into()),
            128..=191 => SPECIAL[(b - 128) as usize],
            _ => char::from_u32(0x410 + u32::from(b - 192)).ok_or("invalid character")?,
        };
        result.push(c);
    }
    Ok(result)
}

pub fn parse_ltx_bytes(input: &[u8]) -> Result<Sections, String> {
    parse_ltx(&decode(input)?)
}

// Semicolon comments outside quoted values. Preserve quoted text verbatim.
fn uncomment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

fn resolve(
    name: &str,
    raw: &BTreeMap<String, Section>,
    done: &mut Sections,
    active: &mut BTreeSet<String>,
    depth: usize,
    budget: &mut usize,
) -> Result<(), String> {
    if done.contains_key(name) { return Ok(()); }
    if depth >= MAX_DEPTH { return Err("inheritance depth exceeded".into()); }
    if !active.insert(name.to_owned()) { return Err(format!("inheritance cycle: {name}")); }
    let section = raw.get(name).ok_or_else(|| format!("unknown parent: {name}"))?;
    let mut values = Values::new();
    fn insert(values: &mut Values, k: &str, v: &str, budget: &mut usize) -> Result<(), String> {
        // Count attempted copies too, bounding repeated parent merges.
        let cost = k.len().saturating_add(v.len()).saturating_add(64);
        *budget = budget.checked_sub(cost).ok_or("expanded LTX exceeds budget")?;
        values.insert(k.to_owned(), v.to_owned());
        Ok(())
    }
    for parent in &section.parents {
        resolve(parent, raw, done, active, depth + 1, budget)?;
        for (k, v) in &done[parent] { insert(&mut values, k, v, budget)?; }
    }
    for (k, v) in &section.values { insert(&mut values, k, v, budget)?; }
    active.remove(name);
    done.insert(name.to_owned(), values);
    Ok(())
}

pub fn parse_ltx(input: &str) -> Result<Sections, String> {
    if input.len() > MAX_INPUT { return Err("LTX exceeds input limit".into()); }
    let mut raw = BTreeMap::<String, Section>::new();
    let mut current = String::new();
    for (i, original) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = uncomment(original).trim();
        let err = |msg: &str| format!("line {}: {msg}", i + 1);
        if line.is_empty() || line.starts_with("//") { continue; }
        if line.starts_with('#') { return Err(err("directives not supported yet")); }
        if let Some(header) = line.strip_prefix('[') {
            let (name, rest) = header.split_once(']').ok_or_else(|| err("missing closing bracket"))?;
            let name = name.trim().to_ascii_lowercase();
            if name.is_empty() || raw.contains_key(&name) { return Err(err("empty or duplicate section")); }
            let mut section = Section::default();
            let rest = rest.trim();
            if !rest.is_empty() {
                let parents = rest.strip_prefix(':').ok_or_else(|| err("unexpected section suffix"))?;
                for parent in parents.split(',') {
                    let parent = parent.trim().to_ascii_lowercase();
                    if parent.is_empty() { return Err(err("empty parent")); }
                    section.parents.push(parent);
                }
            }
            raw.insert(name.clone(), section);
            current = name;
        } else if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_ascii_lowercase();
            if key.is_empty() { return Err(err("empty key")); }
            raw.entry(current.clone()).or_default().values.insert(key, value.trim().to_owned());
        } else {
            return Err(err("unsupported syntax"));
        }
    }
    let mut done = Sections::new();
    let mut active = BTreeSet::new();
    let mut budget = MAX_EXPANDED_BYTES;
    for name in raw.keys() { resolve(name, &raw, &mut done, &mut active, 0, &mut budget)?; }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn simple() { assert_eq!(parse_ltx("[demo]\nvalue=42").unwrap()["demo"]["value"], "42"); }
    #[test] fn directives() { assert!(parse_ltx("#include x").is_err()); }
    #[test] fn malformed() { assert!(parse_ltx("[bad").is_err()); }
    #[test] fn empty() { assert!(parse_ltx("").unwrap().is_empty()); }
    #[test] fn inheritance() {
        let s = parse_ltx("[Child]: base, other\nx=local\n[base]\nx=base\ny=one\n[other]\ny=two\n").unwrap();
        assert_eq!(s["child"]["x"], "local");
        assert_eq!(s["child"]["y"], "two");
    }
    #[test] fn cycle() { assert!(parse_ltx("[a]:b\n[b]:a").is_err()); }
    #[test] fn missing_parent() { assert!(parse_ltx("[a]:b").is_err()); }
    #[test] fn comments() {
        let s = parse_ltx("[a]\nx=\"a;b\" ; comment\ny=2;comment").unwrap();
        assert_eq!(s["a"]["x"], "\"a;b\"");
        assert_eq!(s["a"]["y"], "2");
    }
    #[test] fn cp1251() { assert_eq!(decode(&[0xcf,0xf0,0xe8,0xe2,0xe5,0xf2]).unwrap(), "Привет"); }
    #[test] fn invalid_byte() { assert!(decode(&[0x98]).is_err()); }
    #[test] fn bom() { assert_eq!(decode(b"\xef\xbb\xbf[a]").unwrap(), "[a]"); }
    #[test] fn duplicate() { assert!(parse_ltx("[a]\n[A]").is_err()); }
}
