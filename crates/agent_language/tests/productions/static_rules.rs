//! 2.6 Static rules: S1 names, S2 built-in forms, S3 fixed names, S4 writes,
//! S5 `await`, and the scope early errors of G6.

use super::{accept, accept_bodies, reject_bodies, reject_programs};

#[test]
fn names_resolve_statically() {
    // S1: block scoping, hoisted function declarations, shadowing.
    accept_bodies(&[
        "n = later(); function later() { return 1; }",
        "const x = 1; { const x = 2; n = x; } n = x;",
        "const f = () => g(); function g() { return 1; }",
        "const f = () => f;",
        "const f = (x: number) => { const y = [() => f]; };",
        "for (const x of xs) { const y = x; } for (const x of xs) { n = x; }",
        "try { n = 1; } catch (e) { const f = () => e; }",
        "const f = ([x1, x2 = x1]: number[]) => x2;",
        "const { k, j = k } = { k: 1, j: undefined };",
        "const [p, { q = p }] = [1, { q: undefined }];",
        "const f = ({ k, j = k }: { k: number; j?: number }, m = j) => m;",
    ]);
    accept(
        "function fn3([x1, x2 = x1]: number[]) { return x2; }\nexport async function main({ macro }: CodeContext) {}\n",
    );
    accept(
        "function helper(macro: Macro) { return macro; }\nexport async function main({ macro }: CodeContext) {\n  return { data: helper(macro) };\n}\n",
    );
    insta::assert_snapshot!(reject_bodies(&[
        "n = missing;",
        "const res = await fetch('https://example.com');",
        "n = globalThis;",
        "n = later; const later = 1;",
        "const f = () => later; const later = 1;",
        "const x = x + 1;",
        "const [y = y] = [];",
        "const [p = q, q] = [1, 2];",
        "const { k = j, j } = { k: 1, j: 2 };",
        "{ const inner = 1; } n = inner;",
        "for (const x of x) {}",
        "n = session;",
        "eval('1');",
        "setTimeout(() => 1, 10);",
    ]));
    insta::assert_snapshot!(reject_programs(&[
        "function helper() { return macro; }\nexport async function main({ macro }: CodeContext) {}\n",
        "export async function main({ macro }: CodeContext) {\n  return { data: LATER };\n}\nconst LATER = 1;\n",
        "const TOP = missing;\nexport async function main({ macro }: CodeContext) {}\n",
    ]));
}

#[test]
fn built_in_names_only_in_their_forms() {
    // S2 and A20.
    accept_bodies(&[
        "const t = await Promise.all([1]); const u = await Promise.allSettled([1]);",
        "const t = await Promise.race([1]); const u = await Promise.any([1]);",
        "const t = Promise.resolve(1); const u = Promise.reject(new Error('x'));",
        "const t = JSON.stringify(xs); const u = JSON.stringify(xs, null, 2); const v = JSON.parse('[]');",
        "const t = Object.keys(xs); const u = Object.values(xs); const v = Object.entries(xs); const w = Object.fromEntries([]);",
        "const t = Object.assign({}, { k: 1 }); const u = Object.hasOwn({ k: 1 }, 'k');",
        "const t = Array.isArray(xs); const u = Array.from(xs); const v = Array.from(xs, (x) => x); const w = Array.of(1, 2);",
        "const t = Math.floor(Math.random() * Math.PI + Math.E); const u = Math.max(...xs);",
        "const t = Number('1') + Number.parseInt('2') + Number.MAX_SAFE_INTEGER + Number.EPSILON;",
        "const t = Number.isFinite(1) && Number.isInteger(1) && Number.isSafeInteger(1) && Number.isNaN(1);",
        "const t = String(1) + Boolean(1);",
        "const t = parseInt('1') + parseFloat('1') + (isNaN(1) ? 1 : 0) + (isFinite(1) ? 1 : 0);",
        "const t = encodeURIComponent('a') + decodeURIComponent('a') + encodeURI('a') + decodeURI('a');",
        "const t = Date.now() + Date.parse('2027-01-01') + Date.UTC(2027, 0);",
        "console.log(1); console.info(1); console.debug(1); console.warn(1); console.error(1);",
        "const t = xs.map(String); const u = xs.map(Number); const v = xs.filter(Boolean);",
        "const t = undefined; const u = NaN; const v = -Infinity;",
        "undefined.toBAZ(); undefined(); n = NaN.toFixed(2) ? Infinity[0] : 0;",
        "const e = new Error('x'); n = e instanceof Error ? 1 : 0;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const P = Promise;",
        "const all = Promise.all;",
        "const t = Promise.all(xs, xs);",
        "const t = Promise.resolve();",
        "const t = Promise.all(...[xs]);",
        "const t = JSON.stringify(xs, null);",
        "const t = Object.defineProperty({}, 'k', {});",
        "Object.setPrototypeOf({}, null);",
        "Array.prototype.map = 1;",
        "const t = Math.floor;",
        "const t = Math.PI();",
        "const t = Math?.max(1);",
        "const t = Math['max'](1);",
        "const t = Date();",
        "const t = Map();",
        "const t = String(1, 2);",
        "const t = xs.forEach(String);",
        "const t = xs.map(String, 1);",
        "const t = [console];",
        "const t = { Math };",
        "const t = typeof JSON;",
        "const t = Date.now(1);",
        "const t = Number.foo;",
        "const t = xs instanceof Array;",
        "class Foo {}",
    ]));
}

#[test]
fn fixed_names_stay_fixed() {
    // S3 and A21; G6 redeclarations.
    accept_bodies(&[
        "const x = 1; { const x = 2; }",
        "const f = (x: number) => { { const x = 2; } };",
        "for (let i = 0; i < 1; i++) { let i = 5; }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const Promise = 1;",
        "function String() {}",
        "const JSON = {};",
        "let undefined = 1;",
        "const f = (Math: number) => Math;",
        "const { Error } = { Error: 1 };",
        "const main = 1;",
        "const x = 1; const x = 2;",
        "let x = 1; function x() {}",
        "function f() {} function f() {}",
        "try {} catch (e) { let e = 1; }",
        "const [x, x] = [1, 2];",
    ]));
    insta::assert_snapshot!(reject_programs(&[
        "function main() {}\nexport async function main({ macro }: CodeContext) {}\n",
        "export async function main({ macro }: CodeContext) {\n  const macro = 1;\n}\n",
    ]));
}

#[test]
fn only_let_is_assigned() {
    // S4.
    accept_bodies(&[
        "let x = 1; x = 2; x += 1; x++;",
        "let x; x = 1;",
        "for (let x of xs) { x = 2; }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const x = 1; x = 2;",
        "const x = 1; x++;",
        "const f = (p: number) => { p = 2; };",
        "function g() {} g = 1;",
        "for (const x of xs) { x = 1; }",
        "try {} catch (e) { e = 1; }",
        "missing = 1;",
    ]));
}

#[test]
fn await_only_inside_async() {
    // S5.
    accept_bodies(&[
        "const f = async () => { await a; };",
        "async function g() { for await (const x of xs) {} }",
        "const f = async () => [1].map(async (x) => await x);",
        "async function g(x = async () => await a) { return x; }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const f = () => { await a; };",
        "const f = () => { for await (const x of xs) {} };",
        "function g() { return await a; }",
        "const f = async () => [1].map((x) => await x);",
        "async function g(x = await a) { return x; }",
        "const f = async (x = await a) => x;",
        "const f = async ({ k = await a }: { k: number }) => k;",
    ]));
    insta::assert_snapshot!(reject_programs(&[
        "const v = await Promise.resolve(1);\nexport async function main({ macro }: CodeContext) {}\n"
    ]));
}

#[test]
fn break_and_continue_stay_in_their_loop() {
    // G6.
    accept_bodies(&[
        "while (a) { if (b) { break; } }",
        "for (const x of xs) { { continue; } }",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "break;",
        "continue;",
        "if (a) { break; }",
        "while (a) { const f = () => { break; }; }",
        "for (const x of xs) { function g() { continue; } }",
    ]));
}
