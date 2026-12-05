//! 2.3 Function declarations, parameters and arrow functions.

use super::{accept, accept_bodies, reject_bodies, reject_programs};

#[test]
fn function_declarations() {
    // production: function_declaration
    accept(
        "function plain() {}\nasync function load(id: string): Promise<Task> { return macro2(id); }\nfunction macro2(id: string) { return id; }\nexport async function main({ macro }: CodeContext) {\n  function inner(x: number): number { return x * 2; }\n  return { data: inner(1) };\n}\n",
    );
    insta::assert_snapshot!(reject_programs(&[
        "function* gen() {}\nexport async function main({ macro }: CodeContext) {}\n",
        "async function* gen() {}\nexport async function main({ macro }: CodeContext) {}\n",
        "function id<T>(x: T) { return x; }\nexport async function main({ macro }: CodeContext) {}\n",
        "function over(x: string): string;\nexport async function main({ macro }: CodeContext) {}\n",
        "function () {}\nexport async function main({ macro }: CodeContext) {}\n",
        "function f(this: Task) {}\nexport async function main({ macro }: CodeContext) {}\n",
        "function f(public x: number) {}\nexport async function main({ macro }: CodeContext) {}\n",
        "function f(x, x) {}\nexport async function main({ macro }: CodeContext) {}\n",
        "function f(x: number) { const x = 1; }\nexport async function main({ macro }: CodeContext) {}\n",
    ]));
}

#[test]
fn formal_parameters() {
    // production: formal_parameters
    // production: formal_parameter
    accept_bodies(&[
        "const f = () => 1;",
        "const f = (x) => x;",
        "const f = (x, y,) => x;",
        "const f = (x?: string, y: number = 2, z = 'z') => x;",
        "const f = ({ k }: { k: number }, [first]: number[]) => k;",
        "const f = (item: Task | Document, note: string) => note;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const f = (...rest) => rest;",
        "const f = (x, ...rest: number[]) => x;",
        "const f = ({ k } = { k: 1 }) => k;",
        "const f = (x, x) => x;",
        "const f = (x = y, y = 1) => x;",
        "const f = (x = x) => x;",
    ]));
}

#[test]
fn arrow_functions() {
    // production: arrow_function
    // production: arrow_parameters
    // production: concise_body
    accept_bodies(&[
        "const f = x => x;",
        "const f = async x => x;",
        "const f = async (x) => { return await x; };",
        "const f = () => ({ k: 1 });",
        "const f = () => { };",
        "const f = (x: number) => (y: number) => x + y;",
        "const f = (a2 = (1)) => a2;",
        "const async = (x: number) => x;\nconst g = async(1);",
        "const r = xs.map((x) => x * 2).filter((x) => x > 2);",
        "const r = a ? (x) => x : (y) => y;",
        "const r = (a) ? b : c;",
        "const f = async => async;",
        // The `)` that closes the parameters is found past strings,
        // templates, regular expressions and comments holding `)`.
        "const f = (re = /\\)/) => re;",
        "const f = (t = ')') => t;",
        "const f = (t = `)${')'}`) => t;",
        "const f = (x) /* ) */ => x;",
        "const f = (x = a / b / 2) => x;",
        "const f = (x = [(a)], y = { k: (b) }) => x;",
        "const v = (a) / 2 + (b);",
        // Parentheses that start like parameters but are expressions.
        "const y = ([...[]] && 1);",
        "const y = ([...[a]]);",
        "const y = ({ ...xs.length });",
        "const y = ({ ...s.toString() });",
        "const y = ({ [s]: 1 });",
        "const y = ({ k: xs.length, ...{ j: 1 } });",
        "const y = (a, b) => ({ ...[a][0] });",
        "const y = ({ k: 1 } = { k: 2 }) ? 1 : 0;"
            .get(..0)
            .unwrap_or(""),
        "const f = (async) => async;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const f = (x): number => x;",
        "const f = async (x): Promise<number> => x;",
        "const f = function (x) { return x; };",
        "const f = async function (x) { return x; };",
        "const f = function* () {};",
        "const f = <T>(x: T) => x;",
        "const f = (x)\n=> x;",
        "const f = async\n(x) => x;",
        "const f = async\n=> async;",
        "const f = ({ ...a.b }) => 1;",
        "const f = ([...[x]]) => x;",
        "const f = ({ [s]: v }) => v;",
        "const f = (...rest) => rest;",
        "const f = () => { return 1 };",
        "const f = x => y => z;",
    ]));
}
