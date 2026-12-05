//! Section 6 attacks that are parse errors: escaping the subset (A8-A12,
//! A18, A42) and parser disagreement (A22-A25).

use super::{codes, program};

/// The codes of a body inside `main`.
fn body_codes(body: &str) -> Vec<&'static str> {
    codes(&program(body))
}

#[test]
fn escaping_the_subset() {
    // A8: the constructor route.
    assert_eq!(
        body_codes("[].constructor.constructor('return globalThis')();"),
        ["E-BANNED"]
    );
    // A9: a computed key; the rest is the analyzer's (E-KEY), not a parse error.
    assert_eq!(
        body_codes("const k = 'constructor'; const v = ({})[k][k]('return process')();"),
        Vec::<&str>::new()
    );
    // A10: names that do not exist, and import().
    for name in [
        "globalThis",
        "Deno",
        "fetch",
        "Reflect",
        "Symbol",
        "process",
        "window",
        "require",
    ] {
        assert_eq!(body_codes(&format!("n = {name};")), ["E-NAME"], "{name}");
    }
    assert_eq!(body_codes("eval('1');"), ["E-NAME"]);
    assert_eq!(body_codes("Function('return 1');"), ["E-NAME"]);
    assert_eq!(body_codes("setTimeout('code');"), ["E-NAME"]);
    assert_eq!(body_codes("const m = import('fs');"), ["E-IMPORT"]);
    // A11: an import, a second client.
    assert_eq!(
        codes(
            "import { Macro } from '@macro-inc/sdk';\nexport async function main({ macro }: CodeContext) {}\n"
        ),
        ["E-IMPORT"]
    );
    assert_eq!(
        body_codes("const m = new Macro({ token: 'x' });"),
        ["E-NEW"]
    );
    // A12: the token is unreachable.
    assert_eq!(
        codes("export async function main({ macro, token }: CodeContext) {}\n"),
        ["E-CONTEXT"]
    );
    assert_eq!(
        codes("export async function main(ctx: CodeContext) {\n  return { data: ctx.token };\n}\n"),
        ["E-CONTEXT"]
    );
    // A18: accessors and methods; a function as a property value parses (E-FN is the analyzer's).
    assert_eq!(
        body_codes("const o = { get x() { return 1; } };"),
        ["E-METHOD"]
    );
    assert_eq!(
        body_codes("const o = { toJSON() { return 1; } };"),
        ["E-METHOD"]
    );
    assert_eq!(
        body_codes("const o = { toString: () => 'x' };"),
        Vec::<&str>::new()
    );
    // A20: prototype writes.
    assert_eq!(body_codes("Array.prototype.map = 1;"), ["E-BANNED"]);
    assert_eq!(body_codes("[].__proto__.push = 1;"), ["E-BANNED"]);
    // A parenthesized key names the same property (G7 looks through parentheses).
    assert_eq!(
        body_codes("const proto = ({})[(\"__proto__\")]; proto.method = 'DELETE';"),
        ["E-BANNED"]
    );
    assert_eq!(body_codes("[][(\"__proto__\")].push = 1;"), ["E-BANNED"]);
    assert_eq!(
        body_codes("const c = xs[((\"constructor\"))];"),
        ["E-BANNED"]
    );
    assert_eq!(
        body_codes("const o = { [(\"__proto__\")]: 1 };"),
        ["E-BANNED"]
    );
    assert_eq!(
        body_codes("Object.defineProperty({}, 'k', {});"),
        ["E-NAME"]
    );
    // A21: rebinding built-ins.
    assert_eq!(body_codes("const Promise = 1;"), ["E-REBIND"]);
    // A42: constructors, classes, this.
    assert_eq!(body_codes("const f = new Function('x');"), ["E-NEW"]);
    assert_eq!(body_codes("const p = new Proxy({}, {});"), ["E-NEW"]);
    assert_eq!(
        body_codes("const t = macro.tasks.byId('x'); const u = new t.constructor();"),
        ["E-NEW"]
    );
    assert_eq!(body_codes("class X {}"), ["E-CLASS"]);
    assert_eq!(body_codes("n = this;"), ["E-THIS"]);
    // A50: no for-in.
    assert_eq!(body_codes("for (const k in macro) {}"), ["E-FORIN"]);
}

#[test]
fn parser_disagreement() {
    // A22: escaped letters, look-alike letters, invisible characters.
    assert_eq!(body_codes("m\\u0061cro.tasks.byId('x');"), ["E-CHAR"]);
    assert_eq!(body_codes("\u{0430}cro.tasks.byId('x');"), ["E-CHAR"]);
    assert_eq!(body_codes("macro\u{200B}.tasks.byId('x');"), ["E-CHAR"]);
    // A23: U+2028 ends a line comment; the call after it is read (here
    // `leak` is undeclared, so the refusal shows the code was seen).
    assert_eq!(body_codes("// note\u{2028}leak();"), ["E-NAME"]);
    assert_eq!(
        body_codes("// note\u{2028}await macro.tasks.byId('x').delete();"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("#!/bin/deno\nexport async function main({ macro }: CodeContext) {}\n"),
        ["E-COMMENT"]
    );
    assert_eq!(body_codes("<!-- n = 1;"), ["E-COMMENT"]);
    // A24: no automatic semicolons.
    assert_eq!(
        body_codes("const t = macro\n(macro.tasks.create({ name: 'x' }));"),
        Vec::<&str>::new()
    );
    assert_eq!(body_codes("const t = 1\nn = 2;"), ["E-SEMI"]);
    assert_eq!(body_codes("return\n{ data: 1 };"), ["E-SEMI"]);
    assert_eq!(body_codes("n\n++\nn;"), ["E-SEMI"]);
    // A25: angle brackets TypeScript could read as type arguments.
    assert_eq!(
        body_codes("const run = (x: number) => x; n = run < Task > (macro) ? 1 : 0;"),
        ["E-ANGLE"]
    );
    assert_eq!(body_codes("n = Math.max(a < b, c > (a));"), ["E-ANGLE"]);
    assert_eq!(body_codes("n = a < b >\nc ? 1 : 0;"), ["E-ANGLE"]);
}
