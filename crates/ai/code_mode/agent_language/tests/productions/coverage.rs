//! Every production function has a test, and every parser error code has a
//! snapshot. The analyzer extends the second check with its own codes.

use std::collections::BTreeSet;

use agent_language::{ErrorCode, PRODUCTIONS};

/// This test crate's directory.
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/productions");

#[test]
fn every_production_has_a_test() {
    let mut marked = BTreeSet::new();
    for entry in std::fs::read_dir(DIR).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines() {
                if let Some(name) = line.trim().strip_prefix("// production: ") {
                    marked.insert(name.trim().to_string());
                }
            }
        }
    }
    let missing: Vec<&str> = PRODUCTIONS
        .iter()
        .copied()
        .filter(|p| !marked.contains(*p))
        .collect();
    assert!(
        missing.is_empty(),
        "productions without a test: {missing:?}"
    );
    let unknown: Vec<&String> = marked
        .iter()
        .filter(|m| !PRODUCTIONS.contains(&m.as_str()))
        .collect();
    assert!(
        unknown.is_empty(),
        "markers naming no production: {unknown:?}"
    );
}

#[test]
fn every_parser_code_has_a_snapshot() {
    let mut snapshots = String::new();
    for entry in std::fs::read_dir(format!("{DIR}/snapshots")).unwrap() {
        snapshots.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    let missing: Vec<&str> = ErrorCode::PARSER
        .iter()
        .map(|code| code.as_str())
        .filter(|code| !snapshots.contains(&format!("error[{code}]")))
        .collect();
    assert!(
        missing.is_empty(),
        "parser codes without a snapshot: {missing:?}"
    );
}
