//! 2.1 Lexical grammar: white space, comments, line terminators, names,
//! punctuators and the characters the language refuses.

use super::{accept_bodies, codes, program, reject_bodies, reject_programs};

#[test]
fn white_space_comments_and_line_terminators() {
    // production: ws
    accept_bodies(&[
        "n = 1;",
        "\tn = 1; // a comment",
        "n /* inline */ = 1;",
        "/* multi\n line */ n = 1;",
        "n = 1;\r\nn = 2;\rn = 3;",
        "n = 1;\u{2028}n = 2;\u{2029}n = 3;",
        "// a comment with é and 漢字\nn = 1;",
        "",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = 1; /* never closed",
        "n\u{00A0}= 1;",
        "n =\u{000B}1;",
        "n = 1;\u{200B}",
        "n = 1;\u{FEFF}",
        "n = 1;\u{0007}",
    ]));
}

#[test]
fn a_line_separator_ends_a_line_comment() {
    // A23: the call after U+2028 is code, as in JavaScript; here it is an
    // undeclared name, which proves it was read.
    let src = program("// note\u{2028}leak();");
    assert_eq!(codes(&src), vec!["E-NAME"]);
    let src = program("// note\u{2029}leak();");
    assert_eq!(codes(&src), vec!["E-NAME"]);
    let src = program("// note\rleak();");
    assert_eq!(codes(&src), vec!["E-NAME"]);
}

#[test]
fn html_comments_and_hashbangs_are_refused() {
    insta::assert_snapshot!(reject_programs(&[
        "#!/usr/bin/env deno\nexport async function main({ macro }: CodeContext) {}\n",
        "export async function main({ macro }: CodeContext) {\n  <!-- hidden\n}\n",
        "export async function main({ macro }: CodeContext) {\n  let x = 3;\n  while (x-->0) {}\n}\n",
    ]));
}

#[test]
fn characters_outside_ascii_are_refused_in_code() {
    // A22: an escaped letter, a Cyrillic letter, a zero-width space.
    insta::assert_snapshot!(reject_bodies(&[
        "const m\\u0061cro = 1;",
        "const \u{0430} = 1;",
        "const ab\u{0441} = 1;",
        "n\u{200B}= 1;",
        "const x = 1;\u{3000}",
    ]));
    // Strings, templates, comments and regular expressions may hold them.
    accept_bodies(&[
        "const t = 'caf\u{e9} \u{200B}';",
        "const t = `\u{0430}${a}\u{2028}`;",
        "const r = /\u{0430}+/u;",
        "/* \u{0430} */ n = 1;",
    ]);
}

#[test]
fn identifier_names() {
    // production: identifier_name
    accept_bodies(&[
        "const $ = 1, _ = 2, a1$_ = 3;",
        "const delete_ = 1;",
        "const o = { delete: 1, new: 2, class: 3 };",
        "const v = { if: 1 }.if;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const 1a = 1;",
        "const a-b = 1;",
        "const let = 1;"
    ]));
}

#[test]
fn punctuators() {
    // production: punctuator
    accept_bodies(&[
        "n += 1;",
        "n **= 2;",
        "n ??= 1;",
        "n ||= 1;",
        "n &&= 1;",
        "const t = a === b && a !== c && a == b && a != c && a <= b && a >= c;",
        "const t = a?.toString();",
        "const t = a ? .5 : 1;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = a & b;",
        "n = a | b;",
        "n = a ^ b;",
        "n = ~a;",
        "n = a << 1;",
        "n = a >> 1;",
        "n = a >>> 1;",
        "n &= 1;",
        "n >>>= 1;",
        "n = #a;",
    ]));
}
