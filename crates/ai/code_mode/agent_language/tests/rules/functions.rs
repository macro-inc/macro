//! Functions and types: K-FN, K-FN-FWD, K-ANNOT, K-AS, and the operators
//! K-OP, K-EQ, K-LOGIC, K-AWAIT, K-FLOAT.

use agent_language::ErrorCode;

use super::{Case, accept, refuse};

pub const CASES: &[Case] = &[
    // rule: K-FN
    accept(
        "K-FN",
        "helper_returning_a_task",
        "async function load(m: Macro, name: string) { return await m.tasks.create({ name }); }",
        "const t = await load(macro, 'x'); await t.delete();",
        &["Task.delete", "tasks.create"],
    ),
    accept(
        "K-FN",
        "recursion_returning_data",
        "function depth(n: number): number { return n > 0 ? depth(n - 1) + 1 : 0; }",
        "const d = depth(3);",
        &[],
    ),
    refuse(
        "K-FN",
        "task_or_data_returned",
        "function pick(t: Task, n: number) { if (n > 0) { return t; } return 'none'; }",
        "",
        ErrorCode::Mixed,
    ),
    refuse(
        "K-FN",
        "declared_result_not_met",
        "function pick(t: Task): Channel { return t; }",
        "",
        ErrorCode::ReturnType,
    ),
    // rule: K-FN-FWD
    accept(
        "K-FN-FWD",
        "forward_call_with_a_result_type",
        "async function first(m: Macro) { return await later(m); }\nasync function later(m: Macro): Promise<Task> { return m.tasks.byId('x'); }",
        "const t = await first(macro); await t.delete();",
        &["Task.delete"],
    ),
    refuse(
        "K-FN-FWD",
        "forward_call_without_a_result_type",
        "async function first(m: Macro) { const t = await later(m); return 1; }\nasync function later(m: Macro) { return m.tasks.byId('x'); }",
        "",
        ErrorCode::ReturnType,
    ),
    // rule: K-ANNOT
    accept(
        "K-ANNOT",
        "every_type_form",
        "function n(xs: Array<Task>, p: Promise<string>, r: { t: Task; n: number }, u: Task | null, d: Record<string, number>, pair: [Task, string], s: AsyncIterable<Task>) { return r.t.id; }",
        "",
        &[],
    ),
    refuse(
        "K-ANNOT",
        "task_or_string",
        "function f(x: Task | string) { return 1; }",
        "",
        ErrorCode::Mixed,
    ),
    // rule: K-AS
    accept(
        "K-AS",
        "empty_and_null_casts",
        "",
        "const xs = [] as Task[]; xs.push(task); const n = null as Task | null; const same = task as Task; const sure = task!;",
        &[],
    ),
    refuse(
        "K-AS",
        "cast_changes_nothing",
        "",
        "const c = (task as any).client;",
        ErrorCode::Hidden,
    ),
    // rule: K-OP
    accept(
        "K-OP",
        "arithmetic_and_comparison",
        "",
        "const n = 1 + 2 * 3 - tasks.length; const s = 'a' + id; const b = n > 2; const neg = -n;",
        &[],
    ),
    refuse(
        "K-OP",
        "task_in_arithmetic",
        "",
        "const n = task + 1;",
        ErrorCode::NotData,
    ),
    // rule: K-EQ
    accept(
        "K-EQ",
        "identity_and_tests",
        "",
        "const same = task === channel; const t = typeof task; const nope = !task; const loose = id == null; const nil = task == null;",
        &[],
    ),
    refuse(
        "K-EQ",
        "loose_equality_of_tasks",
        "",
        "const loose = task == channel;",
        ErrorCode::NotData,
    ),
    // rule: K-LOGIC
    accept(
        "K-LOGIC",
        "nullable_handles",
        "",
        "const t = flag ? task : null; const u = t ?? task; const v = t && t.id; const w = t || channel;",
        &[],
    ),
    accept(
        "K-LOGIC",
        "dropped_value_needs_no_join",
        "",
        "flag && console.log('x');",
        &[],
    ),
    refuse(
        "K-LOGIC",
        "task_or_data",
        "",
        "const target = flag ? task : 'none';",
        ErrorCode::Mixed,
    ),
    refuse(
        "K-LOGIC",
        "data_and_task",
        "",
        "const v = flag && task;",
        ErrorCode::Mixed,
    ),
    // rule: K-AWAIT
    accept(
        "K-AWAIT",
        "promise_and_value",
        "",
        "const n = await task.name(); const same = await n;",
        &["Task.name"],
    ),
    refuse(
        "K-AWAIT",
        "await_a_caught_value",
        "",
        "try { await task.delete(); } catch (e) { await e; }",
        ErrorCode::Unknown,
    ),
    // rule: K-FLOAT
    accept(
        "K-FLOAT",
        "awaited_or_held",
        "",
        "await task.rename('x'); const p = task.name(); await p;",
        &["Task.name", "Task.rename"],
    ),
    refuse(
        "K-FLOAT",
        "dropped_promise",
        "",
        "task.rename('x');",
        ErrorCode::Float,
    ),
];
