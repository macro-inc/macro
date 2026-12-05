//! 2.4 Member access, calls, optional chains, `new` (G8), banned names
//! (G7) and the angle-bracket rule (G4) with the type-argument refusal.

use super::{accept_bodies, reject_bodies};

#[test]
fn member_and_call_chains() {
    // production: left_hand_side_expression
    // production: arguments
    accept_bodies(&[
        "const t = macro.tasks;",
        "const t = macro.tasks.byId('x');",
        "const t = xs[0];",
        "const t = xs[xs.length - 1];",
        "const t = s['length'];",
        "const t = macro?.tasks;",
        "const t = xs?.[0];",
        "const t = macro.tasks?.byId('x')?.name();",
        "const t = macro.tasks!.byId('x')!;",
        "const t = Math.max(...xs, 1,);",
        "const t = s.at(0)?.toUpperCase();",
        "const t = macro.tasks.delete;",
        "const t = macro\n  .tasks\n  .byId('x');",
        "const t = macro.tasks.byId('x')\n  .name();",
        "const t = s.toString();",
        "const t = xs[`constructor${a}`];",
        "const f = (x: number) => x; const t = f(1);",
        "const fns = [1]; const t = fns[0];",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const t = macro.tasks.byId?.('x');",
        "const t = macro?.();",
        "const t = s.at`x`;",
        "const t = s?.at`x`;",
        "const t = macro.#client;",
        "const t = macro.;",
        "const t = Math.max(1 2);",
        "const t = Math.max(1,,2);",
        "const t = xs[0;",
    ]));
}

#[test]
fn banned_property_names() {
    // G7, A8, A20, A34.
    insta::assert_snapshot!(reject_bodies(&[
        "const t = xs.constructor;",
        "const t = xs?.constructor;",
        "const t = xs['constructor'];",
        "const t = xs[`prototype`];",
        "const t = xs.__proto__;",
        "const t = [].constructor.constructor('return globalThis')();",
        "const t = macro.tasks['__defineSetter__'];",
        "const t = s.__lookupGetter__;",
        "const t = xs[(\"__proto__\")];",
        "const o = {}; o[((\"__proto__\"))] = 1;",
        "const t = xs[('constructor')];",
        "const t = xs[(`prototype`)];",
        "const t = xs['__proto__'!];",
        "const t = xs['__proto__' as string];",
        "const o = { [(\"__proto__\")]: 1 };",
    ]));
}

#[test]
fn new_expressions() {
    // production: new_expression
    accept_bodies(&[
        "const d = new Date();",
        "const d = new Date('2027-01-15').toISOString();",
        "const m = new Map<string, number>();",
        "const m = new Map([['k', 1]]);",
        "const t = new Set(xs);",
        "const e = new Error('x');",
        "const d = new Date(2027, 0, 15);",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "const m = new Macro({ token: 'x' });",
        "const p = new Promise((resolve) => resolve(1));",
        "const f = new Function('return 1');",
        "const p = new Proxy({}, {});",
        "const t = new macro.tasks.Task();",
        "const d = new Date;",
        "const d = new (Date)();",
        "const d = new Date.UTC();",
        "const m = new Map(xs, xs);",
        "const e = new Error();",
    ]));
}

#[test]
fn angle_brackets_and_type_arguments() {
    // G4 and A25: E-ANGLE; E-TYPEARGS when `<` directly follows a name,
    // `)` or `]` and reads as type arguments before `(` or a template.
    accept_bodies(&[
        "n = a < b && b > c ? 1 : 0;",
        "n = (a < b) === (b > c) ? 1 : 0;",
        "n = a < b || b > c ? 1 : 0;",
        "n = a < b ?? b > c ? 1 : 0;",
        "n = Math.max((a < b) ? 1 : 0, (b > c) ? 1 : 0);",
        "n = a > b && a < c ? 1 : 0;",
        "n = [a < b][0] === [b > c][0] ? 1 : 0;",
        "n = a < b ? 1 : 0; n = b > c ? 1 : 0;",
        "n = a >= b && b <= c ? 1 : 0;",
        "n = a < b >= c ? 1 : 0;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = a < b > (c) ? 1 : 0;",
        "n = Math.max(a < b, c > (a)) ? 1 : 0;",
        "n = Math.max(a < b, c > a) ? 1 : 0;",
        "n = a < b > c ? 1 : 0;",
        "n = a < b\n> c ? 1 : 0;",
        "n = a < b ? c > a : 0;",
        "const run = (x: number) => x; n = run < Task > (macro) ? 1 : 0;",
        "const f = (x: number) => x; n = f<number>(1);",
        "const f = (x: number) => x; n = f<Task[]>(1);",
        "const t = macro.tasks.byId<Task>('x');",
        "const t = Math.max<number>(1);",
        "const t = s.at(0)<string>(1);",
        "const f = (x: number) => x; n = f<number>`x`;",
        "n = 1<number>(2) ? 1 : 0;",
        "n = 'x'<number>(2) ? 1 : 0;",
    ]));
}

#[test]
fn a_pending_angle_reaches_into_brackets() {
    // G4 extended: a `<` stays pending inside brackets opened after it,
    // where a `>` followed by `(`, a template or a line break pairs with it.
    accept_bodies(&[
        "n = a < (b > c) ? 1 : 0;",
        "n = a < (b > -c) ? 1 : 0;",
        "n = `${a < b}${c > (a)}` === s ? 1 : 0;",
        "n = a < b ? 1 : 0; n = [b > (c)][0] ? 1 : 0;",
        "n = Math.max(a < b ? 1 : 0) + Math.max((b > c) ? 1 : 0);",
        "n = (a < b) && [c > (a)][0] ? 1 : 0;",
        // Right operands TypeScript reads as starting an expression.
        "n = a < (b > /=x/.lastIndex) ? 1 : 0;",
        "n = a < (b > +c) ? 1 : 0;",
        "n = a < (b > !c) ? 1 : 0;",
        "n = a < (b > typeof c) ? 1 : 0;",
        "n = a < (b > 'x') ? 1 : 0;",
        "n = a < (b > .5) ? 1 : 0;",
        "n = a < (b > [c][0]) ? 1 : 0;",
        "n = a < (b > { k: 1 }.k) ? 1 : 0;",
        "n = a < (b > null) ? 1 : 0;",
        "n = a < (b > true) ? 1 : 0;",
        "n = a < (b > new Date().getTime()) ? 1 : 0;",
        "n = a < (b > await Promise.resolve(1)) ? 1 : 0;",
        "const of = 1; n = a < (b > of) ? 1 : 0;",
        "const async = 1; n = a < (b > async) ? 1 : 0;",
        "const asx = 1; n = a < (b > asx) ? 1 : 0;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "n = a < (b > (c)) ? 1 : 0;",
        "n = [a < b, (c > (a))][0] ? 1 : 0;",
        "n = a < [b > (c)][0] ? 1 : 0;",
        "n = a < { x: b > (c) }.x ? 1 : 0;",
        "n = a < (b && c > (a)) ? 1 : 0;",
        "n = a < (b >\n c) ? 1 : 0;",
        "n = a < `${b > (c)}`.length ? 1 : 0;",
        "n = a < xs.map((x) => x > (b))[0] ? 1 : 0;",
        "n = a < { [b > (c) ? 's' : 't']: 1 }.s ? 1 : 0;",
        "const f = (x = a < b > (c)) => x;",
        "const { k = a < b > (c) } = { k: 1 };",
        "const [k = a < b > (c)] = xs;",
        "const { k: { j = a < b > (c) } } = { k: { j: 1 } };",
        // `/` (a regular expression), `as`, `satisfies` after the `>`.
        "const v = a < (b > /x/);",
        "const v = a < [b > /x/.test('')];",
        "const v = a < (b > /=x/ > /y/);",
        "const as = 1; n = a < (b > as) ? 1 : 0;",
        "const satisfies = 1; n = a < (b > satisfies) ? 1 : 0;",
        "n = a < (b > /* a\n comment */ c) ? 1 : 0;",
    ]));
}

#[test]
fn a_property_name_stays_on_the_line_of_its_dot() {
    // No line terminator between `.` or `?.` and the name.
    accept_bodies(&["const t = macro\n  .tasks\n  ?.byId('x');"]);
    insta::assert_snapshot!(reject_bodies(&[
        "const t = macro.\n  tasks;",
        "const t = macro?.\n  tasks;"
    ]));
}
