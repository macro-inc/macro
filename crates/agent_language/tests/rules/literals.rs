//! Literals: K-LIT, K-TEMPLATE, K-ARRAY, K-OBJECT, K-NOFN.

use agent_language::ErrorCode;

use super::{Case, accept, refuse};

pub const CASES: &[Case] = &[
    // rule: K-LIT
    accept(
        "K-LIT",
        "every_literal",
        "",
        "const a = null; const b = 1; const c = 'x'; const d = true; const e = /x/g; const f = undefined;",
        &[],
    ),
    // rule: K-TEMPLATE
    accept(
        "K-TEMPLATE",
        "data_and_raw_substitutions",
        "",
        "const s = `id ${id} ${tasks.length} ${'abc'.at}`;",
        &[],
    ),
    refuse(
        "K-TEMPLATE",
        "sdk_object_in_a_template",
        "",
        "const s = `${channel}`;",
        ErrorCode::NotData,
    ),
    // rule: K-ARRAY
    accept(
        "K-ARRAY",
        "tuple_and_list",
        "",
        "const pair = [task, channel]; await pair[0].rename('x'); const both = [...tasks, task];",
        &["Task.rename"],
    ),
    accept(
        "K-ARRAY",
        "data_and_empty",
        "",
        "const xs = [1, 'a', [], { a: 1 }]; const none = [];",
        &[],
    ),
    refuse(
        "K-ARRAY",
        "spread_of_data_with_a_task",
        "",
        "const mixed = [...ids, task];",
        ErrorCode::Mixed,
    ),
    refuse(
        "K-ARRAY",
        "caught_value_in_an_array",
        "",
        "try { await task.delete(); } catch (e) { const xs = [e]; }",
        ErrorCode::Kind,
    ),
    // rule: K-OBJECT
    accept(
        "K-OBJECT",
        "record_of_a_task",
        "",
        "const o = { ...{ a: 1 }, ['k' + id]: 2, task, n: 1 }; await o.task.rename('x');",
        &["Task.rename"],
    ),
    refuse(
        "K-OBJECT",
        "spread_after_a_task_field",
        "",
        "const o = { task, ...{ task: 1 } };",
        ErrorCode::Mixed,
    ),
    refuse(
        "K-OBJECT",
        "task_under_a_computed_key",
        "",
        "const o = { [id]: task };",
        ErrorCode::NotData,
    ),
    // rule: K-NOFN
    accept(
        "K-NOFN",
        "const_arrow_and_callbacks",
        "",
        "const double = (n: number) => n * 2; const x = double(2); const ys = ids.map((y) => y + '!');",
        &[],
    ),
    refuse(
        "K-NOFN",
        "arrow_in_an_array",
        "",
        "const fns = [() => 1];",
        ErrorCode::Fn,
    ),
    refuse(
        "K-NOFN",
        "arrow_passed_to_a_function",
        "function apply(f: number) { return f; }",
        "const r = apply(() => 1);",
        ErrorCode::Fn,
    ),
    refuse(
        "K-NOFN",
        "arrow_passed_to_the_sdk",
        "",
        "await channel.send(() => 'x');",
        ErrorCode::Fn,
    ),
];
