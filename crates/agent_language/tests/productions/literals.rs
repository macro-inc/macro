//! Literals: numbers (with ECMAScript rounding), strings and escapes,
//! templates (cooked), regular expressions.

use agent_language::ast::{ExpressionKind, ModuleItem};

use super::{accept, accept_bodies, reject_bodies, reject_programs};

/// The value of `literal` as the initializer of a top-level constant.
fn value(literal: &str) -> ExpressionKind {
    let src = format!(
        "const v = {literal};\nexport async function main({{ macro }}: CodeContext) {{\n  return {{ data: v }};\n}}\n"
    );
    let module = accept(&src);
    match module.items.first() {
        Some(ModuleItem::Lexical(declaration)) => {
            declaration.bindings[0].init.clone().unwrap().kind
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// The number `literal` stands for.
fn number(literal: &str) -> f64 {
    match value(literal) {
        ExpressionKind::Number(n) => n,
        other => panic!("not a number: {other:?}"),
    }
}

/// The cooked string `literal` stands for.
fn string(literal: &str) -> String {
    match value(literal) {
        ExpressionKind::String(s) => s.to_string_lossy(),
        ExpressionKind::Template(t) => t.quasis[0].cooked.to_string_lossy(),
        other => panic!("not a string: {other:?}"),
    }
}

#[test]
fn numeric_literals() {
    // production: numeric_literal
    assert_eq!(number("0"), 0.0);
    assert_eq!(number("42"), 42.0);
    assert_eq!(number("1_000_000"), 1_000_000.0);
    assert_eq!(number("3.25"), 3.25);
    assert_eq!(number(".5"), 0.5);
    assert_eq!(number("5."), 5.0);
    assert_eq!(number("1e3"), 1000.0);
    assert_eq!(number("2.5E-3"), 0.0025);
    assert_eq!(number("0x1F"), 31.0);
    assert_eq!(number("0o17"), 15.0);
    assert_eq!(number("0b1010_1010"), 170.0);
    assert_eq!(number("0.1"), 0.1);
    // Correct rounding: 2^53 + 1 rounds to even, beyond u64 still rounds.
    assert_eq!(number("9007199254740993"), 9_007_199_254_740_992.0);
    assert_eq!(number("0x20000000000001"), 9_007_199_254_740_992.0);
    assert_eq!(number("0x20000000000003"), 9_007_199_254_740_996.0);
    assert_eq!(number("0xFFFFFFFFFFFFFFFFFFFF"), 1.2089258196146292e24);
    assert_eq!(number("1e400"), f64::INFINITY);
    // Over 127 significant bits: the bits past the kept ones still decide
    // a tie (as JavaScript's Number() does; values from Python's float(int)).
    assert_eq!(
        number("0x400000000000020000000000000000001").to_bits(),
        0x4810_0000_0000_0001
    );
    assert_eq!(
        number("0x400000000000020000000000000000000").to_bits(),
        0x4810_0000_0000_0000
    );
    assert_eq!(
        number("0x100000000000000000000000000000000000000000000000000").to_bits(),
        0x4c70_0000_0000_0000
    );
    assert_eq!(
        number("0xffffffffffffffffffffffffffffffffffffffff").to_bits(),
        0x49f0_0000_0000_0000
    );
    assert_eq!(
        number(&format!("0b1{}1{}1", "0".repeat(52), "0".repeat(86))).to_bits(),
        0x48b0_0000_0000_0001
    );
    assert_eq!(
        number(&format!("0o1{}4{}1", "0".repeat(17), "0".repeat(26))).to_bits(),
        0x4860_0000_0000_0001
    );
    assert_eq!(
        number("2.2250738585072011e-308"),
        2.225_073_858_507_201e-308
    );
    insta::assert_snapshot!(reject_bodies(&[
        "n = 012;",
        "n = 08;",
        "n = 1_;",
        "n = 1__0;",
        "n = 0_1;",
        "n = 1._5;",
        "n = 0x;",
        "n = 1e;",
        "n = 3in;",
        "n = 10n;",
        "n = 1.toString();",
    ]));
}

#[test]
fn string_literals() {
    // production: string_literal
    assert_eq!(string("'a'"), "a");
    assert_eq!(string("\"\""), "");
    assert_eq!(string("'it\\'s'"), "it's");
    assert_eq!(string("\"\\\"q\\\"\""), "\"q\"");
    assert_eq!(string("'a\u{2028}b'"), "a\u{2028}b");
    assert_eq!(string("'caf\u{e9}'"), "caf\u{e9}");
    insta::assert_snapshot!(reject_bodies(&[
        "const t = 'open;",
        "const t = 'one\ntwo';",
        "const t = \"mixed';"
    ]));
}

#[test]
fn escape_sequences() {
    // production: escape_sequence
    assert_eq!(string("'\\n\\t\\r\\b\\f\\v\\0'"), "\n\t\r\u{8}\u{c}\u{b}\0");
    assert_eq!(string("'\\x41\\u0042\\u{43}\\u{1F600}'"), "ABC\u{1F600}");
    assert_eq!(string("'\\a\\$\\`'"), "a$`");
    assert_eq!(string("'line\\\ncontinued'"), "linecontinued");
    assert_eq!(string("'line\\\r\ncontinued'"), "linecontinued");
    match value("'\\uD800'") {
        ExpressionKind::String(s) => assert_eq!(s.units, vec![0xD800]),
        other => panic!("{other:?}"),
    }
    insta::assert_snapshot!(reject_bodies(&[
        "const t = '\\01';",
        "const t = '\\1';",
        "const t = '\\8';",
        "const t = '\\x4';",
        "const t = '\\u004';",
        "const t = '\\u{110000}';",
        "const t = '\\u{}';",
        "const t = `\\1`;",
    ]));
}

#[test]
fn template_literals() {
    // production: template_literal
    assert_eq!(string("`plain`"), "plain");
    assert_eq!(string("`a\r\nb\rc`"), "a\nb\nc");
    assert_eq!(string("`\\u0041${''}`"), "A");
    assert_eq!(string("`a$b$`"), "a$b$");
    accept_bodies(&[
        "const t = ``;",
        "const t = `${a}`;",
        "const t = `x ${a} y ${`inner ${b}`} z`;",
        "const t = `${{ a }.a}`;",
        "const t = `multi\nline ${a + b}`;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const t = `open ${a};",
        "const t = `${a, b}`;",
        "const t = `${}`;",
        "const t = `never closed",
    ]));
}

#[test]
fn regular_expression_literals() {
    // production: regular_expression_literal
    match value("/a[/]b\\/c/giu") {
        ExpressionKind::Regex { pattern, flags } => {
            assert_eq!(pattern, "a[/]b\\/c");
            assert_eq!(flags, "giu");
        }
        other => panic!("{other:?}"),
    }
    accept_bodies(&[
        "const r = /x/;",
        "const r = /x/dgimsy;",
        "const r = /[\\p{L}]+/v;",
        "const t = s.replace(/a/g, 'b');",
        "n = a / b / c;",
        "n /= 2;",
        "const r = /=/;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const r = /(/;",
        "const r = /x/gg;",
        "const r = /x/uv;",
        "const r = /x/q;",
        "const r = /x\n/;",
        "const r = /[/;",
        "const r = /a\\\n/;",
        "const r = /\\p{Nope}/u;",
    ]));
}

#[test]
fn literal_after_reserved_shapes() {
    insta::assert_snapshot!(reject_programs(&[
        "export async function main({ macro }: CodeContext) {\n  return { data: 1 } 2;\n}\n",
    ]));
}
