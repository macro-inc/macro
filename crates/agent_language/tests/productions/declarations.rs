//! 2.3 Lexical declarations and binding patterns.

use super::{accept_bodies, reject_bodies};

#[test]
fn lexical_declarations() {
    // production: lexical_declaration
    // production: lexical_binding
    // production: initializer
    accept_bodies(&[
        "const x = 1;",
        "let y;",
        "let y: number;",
        "const x: number = 1, y = 2;",
        "let p: Task | null = null;",
        "const xs2: Array<Task>= [];",
        "const { length } = s;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const x;",
        "const x: number;",
        "let { length };",
        "let [first];",
        "const x = ;",
        "const = 1;",
        "let x = 1,;",
        "const enum E { A }",
        "var x = 1;",
    ]));
}

#[test]
fn binding_identifiers() {
    // production: binding_identifier
    accept_bodies(&[
        "const of = 1;",
        "const async = 1;",
        "const type = 1;",
        "let as = 1;",
        "const value = 1;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const let = 1;",
        "const await = 1;",
        "const yield = 1;",
        "const static = 1;",
        "const arguments = 1;",
        "const eval = 1;",
        "const this = 1;",
        "let interface = 1;",
    ]));
}

#[test]
fn binding_patterns() {
    // production: binding_pattern
    // production: object_binding_pattern
    // production: array_binding_pattern
    // production: binding_property
    // production: binding_element
    accept_bodies(&[
        "const {} = { k: 1 };",
        "const { k } = { k: 1 };",
        "const { k = 2 } = { k: 1 };",
        "const { k: renamed } = { k: 1 };",
        "const { k: { inner } } = { k: { inner: 1 } };",
        "const { k: [first = 0] = [] } = { k: [1] };",
        "const { 'due-date': due, 7: seven } = { 'due-date': 1, 7: 2 };",
        "const { k, ...others } = { k: 1, j: 2 };",
        "const { ...all } = { k: 1 };",
        "const [] = xs;",
        "const [first] = xs;",
        "const [, second] = xs;",
        "const [x1, , x3] = xs;",
        "const [head, ...tail] = xs;",
        "const [[deep]] = [[1]];",
        "const [{ k }] = [{ k: 1 }];",
        "const [x1 = 1, { k } = { k: 2 }] = [];",
        "const { delete: d, new: w } = { delete: 1, new: 2 };",
        "const { k, } = { k: 1 };",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const { [s]: v } = { k: 1 };",
        "const { ...rest, k } = { k: 1 };",
        "const { ...{ k } } = { k: 1 };",
        "const [...[x1]] = xs;",
        "const [...rest, last] = xs;",
        "const { constructor } = {};",
        "const { 'prototype': p } = {};",
        "const { __proto__: p } = {};",
        "const { let } = { let: 1 };",
        "const { k: } = { k: 1 };",
        "const { k = } = { k: 1 };",
        "const { a.b } = {};",
    ]));
}

#[test]
fn literal_property_names() {
    // production: literal_property_name
    accept_bodies(&[
        "const o = { name: 1, 'two words': 2, 3: 3, 0x10: 4, if: 5 };",
        "const { name, 'two words': tw, 3: three } = { name: 1, 'two words': 2, 3: 3 };",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const o = { constructor: 1 };",
        "const o = { 'constructor': 1 };",
        "const o = { '\\u0063onstructor': 1 };",
        "const o = { __proto__: null };",
        "const o = { __defineGetter__: 1 };",
        "const o = { __lookupSetter__: 1 };",
    ]));
}
