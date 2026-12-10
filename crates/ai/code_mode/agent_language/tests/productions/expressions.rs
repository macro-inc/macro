//! 2.4 Expressions: assignment, conditional, the binary levels, unary and
//! update expressions, primary expressions and literals of arrays and objects.

use agent_language::BINARY_LEVELS;
use agent_language::ast::{BinaryOperator, ExpressionKind, ModuleItem};

use super::{accept, accept_bodies, reject_bodies};

/// The initializer of `const v = <expression>;` at the top level.
fn tree_of(expression: &str) -> ExpressionKind {
    let src = format!(
        "const v = {expression};\nexport async function main({{ macro }}: CodeContext) {{}}\n"
    );
    let module = accept(&src);
    match module.items.first() {
        Some(ModuleItem::Lexical(declaration)) => {
            declaration.bindings[0].init.clone().unwrap().kind
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn expressions_and_assignments() {
    // production: expression
    // production: assignment_expression
    accept_bodies(&[
        "n = 1;",
        "n += 1; n -= 1; n *= 2; n /= 2; n %= 2; n **= 2;",
        "n ||= 1; n &&= 1; n ??= 1;",
        "const o = { k: 1 }; o.k = 2; o['k'] = 3;",
        "const o = { k: { j: 1 } }; o.k!.j = 2; o.k.j = 3;",
        "for (let i = 0; i < 2; i = i + 1) {}",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = a, b;",
        "const x = (n = 1);",
        "const x = n++;",
        "if (n = 1) {}",
        "const f = () => n++;",
        "(n) = 1;",
        "n! = 1;",
        "const o = { k: 1 }; o?.k = 2;",
        "a + 1 = 2;",
        "const o = { k: { j: 1 } }; o?.k.j = 2;",
        "const o = { k: [1] }; o?.k[0] = 2;",
        "const o = { k: { j: 1 } }; o?.k!.j = 2;",
        "const o = { m: () => ({ j: 1 }) }; o?.m().j = 2;",
        "const o = [{ j: 1 }]; o?.[0].j = 2;",
        "a = 2;",
        "xs = [];",
        "Math = 1;",
        "Math.PI = 3;",
        "undefined = 1;",
    ]));
}

#[test]
fn conditional_expressions() {
    // production: conditional_expression
    accept_bodies(&["n = a ? b : c;", "n = a ? b ? 1 : 2 : c ? 3 : 4;"]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = a ? b;",
        "n = a ? : c;",
        "n = a ? (b, c) : c;"
    ]));
}

#[test]
fn binary_levels_follow_the_table() {
    // production: binary_expression
    let names: Vec<&str> = BINARY_LEVELS.iter().map(|(name, _, _)| *name).collect();
    assert_eq!(
        names,
        [
            "LogicalORExpression",
            "CoalesceExpression",
            "LogicalANDExpression",
            "EqualityExpression",
            "RelationalExpression",
            "AdditiveExpression",
            "MultiplicativeExpression",
            "ExponentiationExpression"
        ]
    );

    // Precedence and associativity: `a + b * c` is `a + (b * c)`; `a - b - c`
    // is `(a - b) - c`; `a ** b ** c` is `a ** (b ** c)`.
    let ExpressionKind::Binary {
        operator, right, ..
    } = tree_of("1 + 2 * 3")
    else {
        panic!()
    };
    assert_eq!(operator, BinaryOperator::Add);
    assert!(matches!(
        right.kind,
        ExpressionKind::Binary {
            operator: BinaryOperator::Multiply,
            ..
        }
    ));
    let ExpressionKind::Binary { left, .. } = tree_of("1 - 2 - 3") else {
        panic!()
    };
    assert!(matches!(
        left.kind,
        ExpressionKind::Binary {
            operator: BinaryOperator::Subtract,
            ..
        }
    ));
    let ExpressionKind::Binary { right, .. } = tree_of("2 ** 3 ** 2") else {
        panic!()
    };
    assert!(matches!(
        right.kind,
        ExpressionKind::Binary {
            operator: BinaryOperator::Exponent,
            ..
        }
    ));
    let ExpressionKind::Binary { operator, .. } = tree_of("1 || 2 && 3") else {
        panic!()
    };
    assert_eq!(operator, BinaryOperator::Or);
    assert!(matches!(
        tree_of("1 + 2 as number"),
        ExpressionKind::As { .. }
    ));
    assert!(matches!(
        tree_of("null as unknown as string"),
        ExpressionKind::As { .. }
    ));

    accept_bodies(&[
        "n = a || b && c;",
        "n = a ?? b ?? c;",
        "n = (a ?? b) || c;",
        "n = a ?? (b && c);",
        "n = a === b || a !== c || a == b || a != c;",
        "n = a < b || a > c;",
        "n = a <= b && a >= c;",
        "n = a + b - c * a / b % c;",
        "n = (-a) ** 2;",
        "n = 2 ** -a;",
        "const v = await a; n = v ** 2;",
        "n = 2 ** (await a);",
        "n = (await a) * 2;",
        "const e = new Error('x'); n = e instanceof Error ? 1 : 0;",
        "const t = [] as Task[];",
        "const t = xs as const;",
        "const t = a as number + 1;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = a ?? b || c;",
        "n = a || b ?? c;",
        "n = a ?? b && c;",
        "n = -a ** 2;",
        "n = typeof a ** 2;",
        "n = (await a) ** 2;",
        "n = (await a as number) ** 2;",
        "n = (await a)! ** 2;",
        "n = ((await a)) ** 2;",
        "n = 'k' in xs ? 1 : 0;",
        "const t = xs satisfies number[];",
        "n = a instanceof 'Error';",
        "n = a +;",
    ]));
}

#[test]
fn unary_and_update_expressions() {
    // production: unary_expression
    // production: update_expression
    accept_bodies(&[
        "n = -a + +b - !c;",
        "n = typeof a === 'number' ? 1 : 0;",
        "n = !!a ? 1 : 0;",
        "n++; n--; ++n; --n;",
        "n = - - a;",
        "const v = await Promise.resolve(1);",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "delete xs[0];",
        "void a;",
        "n = <number>a;",
        "yield a;",
        "n = ~a;",
        "n++ ++;",
        "++n++;",
    ]));
}

#[test]
fn primary_expressions() {
    // production: primary_expression
    // production: parenthesized_expression
    accept_bodies(&[
        "n = a;",
        "const t = null; const f = true; const g = false;",
        "const t = 'x' + \"y\" + `z` + 1 + 0.5;",
        "const r = /x/g;",
        "n = (a);",
        "n = ((a + b) * c);",
        "const u = undefined; const nn = NaN; const inf = Infinity;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = this;",
        "n = super.x;",
        "n = class {};",
        "n = import('fs');",
        "n = import.meta;",
        "n = ();",
        "n = (a;",
        "n = if;",
        "n = @a;",
        "n = new.target;",
    ]));
}

#[test]
fn array_literals() {
    // production: array_literal
    accept_bodies(&[
        "const t = [];",
        "const t = [1];",
        "const t = [1, 2,];",
        "const t = [...xs, ...[1]];",
        "const t = [[1, [2]], { k: [3] }];",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const t = [1,, 2];",
        "const t = [,];",
        "const t = [1 2];",
        "const t = [1;"
    ]));
}

#[test]
fn object_literals() {
    // production: object_literal
    // production: property_definition
    accept_bodies(&[
        "const o = {};",
        "const o = { a };",
        "const o = { a, b: 2, 'c-d': 3, 4: 4, [s]: 5, ...{ e: 6 }, };",
        "const o = { get: 1, set: 2, async: 3 };",
        "const o = { at: 'x' };",
        "const o = { k: { j: { i: 1 } } };",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const o = { m() { return 1; } };",
        "const o = { get x() { return 1; } };",
        "const o = { set x(v) {} };",
        "const o = { async m() {} };",
        "const o = { *m() {} };",
        "const o = { get 'x'() { return 1; } };",
        "const o = { set 1(v) {} };",
        "const o = { get [s]() { return 1; } };",
        "const o = { a = 1 };",
        "const o = { this };",
        "const o = { ['constructor']: 1 };",
        "const o = { a: 1 b: 2 };",
        "const o = { a: };",
    ]));
}

/// Fuzz find (parse_structured): after `(`, an object literal with a computed
/// key was refused as a destructuring pattern instead of read as an expression.
#[test]
fn parenthesized_object_with_computed_key() {
    accept_bodies(&[
        "const o = ({ [0]: 0 });",
        "const o = ({ [s]: 1 } ?? 0);",
        "const o = ({ [0]: 0 }).x;",
        "const f = (p = ({ [0]: 0 })) => p;",
    ]);
}
