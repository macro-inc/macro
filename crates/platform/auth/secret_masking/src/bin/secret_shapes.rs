//! Prints every secret of a known shape in the text on stdin, one JSON
//! object a line (`{"kind":"slackToken","secret":"…"}`), for tools outside
//! Rust that replace secrets their own way.

use std::io::{Read, Write};

#[derive(serde::Serialize)]
struct Line<'text> {
    kind: secret_masking::SecretKind,
    secret: &'text str,
}

fn main() -> Result<(), rootcause::Report> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;

    let mut out = std::io::stdout().lock();
    for found in secret_masking::find_shapes(&text) {
        let line = serde_json::to_string(&Line {
            kind: found.kind,
            secret: found.secret,
        })?;
        writeln!(out, "{line}")?;
    }
    Ok(())
}
