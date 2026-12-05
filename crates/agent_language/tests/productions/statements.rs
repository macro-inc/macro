//! 2.3 Statements, G1 (no automatic semicolons) and G2 (restricted
//! productions).

use super::{accept_bodies, reject_bodies, reject_programs};

#[test]
fn statement_list_items_and_blocks() {
    // production: statement_list_item
    // production: statement
    // production: block
    // production: empty_statement
    accept_bodies(&[
        "{}",
        "{ { n = 1; } }",
        ";",
        ";;",
        "function inner() { return 1; } n = inner();",
        "async function later() { return 1; } n = 1;",
        "const async = (x: number) => x; async(1);",
        "const x = 1; let y = 2; y = x;",
        "{ const a = 9; n = a; }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "{ n = 1;",
        "if (a) const x = 1;",
        "if (a) function f() {}",
        "while (a) let x = 1;",
        "switch (a) { case 1: break; }",
        "do { n++; } while (n < 3);",
        "with (a) {}",
        "debugger;",
        "outer: while (a) {}",
        "class Inner {}",
        "export const x = 1;",
        "@dec n = 1;",
    ]));
}

#[test]
fn expression_statements_and_semicolons() {
    // production: expression_statement
    accept_bodies(&[
        "n = 1;",
        "n++;",
        "--n;",
        "n += a * b;",
        "await macro.tasks.byId('x').name();",
        "`${a}`;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = 1",
        "n = 1\nn = 2\nn = 3;",
        "n = 1 n = 2;",
        "n = a b;",
        "n = 1, n = 2;",
        "n\n++\nn;",
        "{ n = 1 }",
        "const type = 1;\ntype\nn = 2;",
        "if (a) { return }",
    ]));
}

#[test]
fn a_missing_semicolon_list_is_capped() {
    // 30 missing: 20 listed and "9 more"; 21 missing: all 20 others listed.
    let body: String = (0..30).map(|i| format!("    n = {i}\n")).collect();
    let exactly: String = (0..21).map(|i| format!("    n = {i}\n")).collect();
    insta::assert_snapshot!(reject_bodies(&[&body, &exactly]));
}

#[test]
fn if_statements() {
    // production: if_statement
    accept_bodies(&[
        "if (a) n = 1;",
        "if (a) { n = 1; } else { n = 2; }",
        "if (a) n = 1; else if (b) n = 2; else n = 3;",
        "if (a) if (b) n = 1; else n = 2;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "if a { n = 1; }",
        "if (a, b) {}",
        "if () {}",
        "if (a) else {}"
    ]));
}

#[test]
fn iteration_statements() {
    // production: iteration_statement
    // production: while_statement
    // production: for_statement
    accept_bodies(&[
        "while (n < 3) n++;",
        "while (true) { break; }",
        "for (let i = 0; i < 3; i++) { n += i; }",
        "for (let i = 0, j = 3; i < j; i++) {}",
        "for (let i = 0;;) { break; }",
        "for (const i = 0; i < 1;) { break; }",
        "for (let i: number = 0; i < 3; i += 1) {}",
        "for (const x of xs) { n += x; }",
        "for (let x of xs) { x = 1; }",
        "for (const [i, x] of xs.entries()) { n += i + x; }",
        "for (const { length } of ['a']) { n += length; }",
        "for await (const x of xs) { n += x; }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "for (const k in xs) {}",
        "for (var i = 0; i < 3; i++) {}",
        "for (;;) {}",
        "for (n = 0; n < 3; n++) {}",
        "for (n of xs) {}",
        "for (let i = 0; i < 3; i++, n++) {}",
        "for await (let i = 0; i < 3; i++) {}",
        "for (const x of xs, xs) {}",
        "for (const x: number of xs) {}",
        "for (const x of xs {}",
        "while n < 3 {}",
    ]));
}

#[test]
fn jumps() {
    // production: continue_statement
    // production: break_statement
    // production: return_statement
    // production: throw_statement
    accept_bodies(&[
        "while (a) { continue; }",
        "while (a) { break; }",
        "return;",
        "return { data: 1 };",
        "while (a) { if (b) break; else continue; }",
        "throw new Error('stop');",
        "throw 'plain';",
        "if (a) return\n;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "while (a) { break outer; }",
        "while (a) { continue outer; }",
        "return\n{ data: 1 };",
        "return 1\n",
        "throw\nnew Error('x');",
        "while (a) { break }",
        "throw new Error('x')",
    ]));
}

#[test]
fn try_statements() {
    // production: try_statement
    // production: catch
    // production: catch_parameter
    accept_bodies(&[
        "try { n = 1; } catch (error) { n = 2; }",
        "try { n = 1; } catch { n = 2; }",
        "try { n = 1; } finally { n = 2; }",
        "try { n = 1; } catch (e: unknown) { n = 2; } finally { n = 3; }",
        "try { n = 1; } catch (e) { const message = e instanceof Error ? e.message : String(e); }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "try { n = 1; }",
        "try n = 1; catch (e) {}",
        "try {} catch ({ message }) {}",
        "try {} catch (e) n = 1;",
        "try {} catch (let) {}",
    ]));
}

#[test]
fn restricted_productions_keep_their_line_rules() {
    // G2: a break after these words, or before these tokens, is refused.
    insta::assert_snapshot!(reject_programs(&[
        "export async function main({ macro }: CodeContext) {\n  const f = (x: number)\n    => x;\n}\n",
        "export async function main({ macro }: CodeContext) {\n  const f = x\n    => x;\n}\n",
        "export async function main({ macro }: CodeContext) {\n  let n = 1;\n  n\n  ++;\n}\n",
        "export async function main({ macro }: CodeContext) {\n  const x = 1\n  as number;\n}\n",
        "export async function main({ macro }: CodeContext) {\n  const x = a\n  !;\n}\n",
    ]));
}
