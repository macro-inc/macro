//! Per-production tests of the parser and static rules: accepted examples
//! (plainest use and edges) and near misses (one small edit from valid)
//! whose rendered diagnostics are snapshots. Each test names the
//! productions it covers with a `// production: <name>` marker; the
//! coverage test checks every production and every parser error code.

mod attacks;
mod coverage;
mod declarations;
mod examples;
mod expressions;
mod functions;
mod lexical;
mod limits;
mod literals;
mod members_calls;
mod program;
mod spans;
mod statements;
mod static_rules;
mod tree;
mod types;

use agent_language::{Diagnostic, Module, parse};

/// A program whose `main` holds `body` in its own block, after a prelude
/// declaring `a`, `b`, `c`, `n` (a `let`), `xs` and `s`.
pub fn program(body: &str) -> String {
    format!(
        "export async function main({{ macro }}: CodeContext) {{\n  const a = 1, b = 2, c = 3;\n  let n = 0;\n  const xs = [1, 2, 3];\n  const s = 'text';\n  {{\n{body}\n  }}\n  return {{ data: n }};\n}}\n"
    )
}

/// Every diagnostic rendered.
pub fn render_all(src: &str, diagnostics: &[Diagnostic]) -> String {
    diagnostics.iter().map(|d| d.render(src)).collect()
}

/// Parses `src` and fails the test if it is refused.
pub fn accept(src: &str) -> Module {
    match parse(src) {
        Ok(module) => module,
        Err(diagnostics) => panic!("refused:\n{src}\n{}", render_all(src, &diagnostics)),
    }
}

/// Accepts each body inside [`program`].
pub fn accept_bodies(bodies: &[&str]) {
    for body in bodies {
        accept(&program(body));
    }
}

/// The rendered diagnostics of `src`, which must be refused.
pub fn reject(src: &str) -> String {
    match parse(src) {
        Ok(_) => panic!("accepted, expected a refusal:\n{src}"),
        Err(diagnostics) => render_all(src, &diagnostics),
    }
}

/// Each program refused, as one snapshot: the case, then its diagnostic.
pub fn reject_programs(sources: &[&str]) -> String {
    sources
        .iter()
        .map(|src| {
            format!(
                "=== {}\n{}",
                src.trim_end().replace('\n', "\u{23CE}"),
                reject(src)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Each body inside [`program`] refused, as one snapshot.
pub fn reject_bodies(bodies: &[&str]) -> String {
    bodies
        .iter()
        .map(|body| {
            format!(
                "=== {}\n{}",
                body.trim().replace('\n', "\u{23CE}"),
                reject(&program(body))
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The codes `src` is refused with.
pub fn codes(src: &str) -> Vec<&'static str> {
    match parse(src) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|d| d.code.as_str()).collect(),
    }
}
