//! Calls: K-SDKCALL, K-MODULE, K-CALL, K-BUILTIN, K-DATACALL, K-LISTCALL,
//! K-THEN, K-CALLBACK.

use agent_language::ErrorCode;

use super::{Case, accept, refuse};

pub const CASES: &[Case] = &[
    // rule: K-SDKCALL
    accept(
        "K-SDKCALL",
        "create_then_rename",
        "",
        "const t = await macro.tasks.create({ name: 'x', assignees: [] }); await t.rename('y');",
        &["Task.rename", "tasks.create"],
    ),
    accept(
        "K-SDKCALL",
        "optional_call_and_spread_of_data",
        "",
        "await task?.rename(...['y']);",
        &["Task.rename"],
    ),
    refuse(
        "K-SDKCALL",
        "property_called",
        "",
        "await task.id();",
        ErrorCode::NotCallable,
    ),
    refuse(
        "K-SDKCALL",
        "promise_argument",
        "",
        "await channel.send(task.name());",
        ErrorCode::SdkArg,
    ),
    refuse(
        "K-SDKCALL",
        "no_such_method",
        "",
        "await task.nothing();",
        ErrorCode::NoMember,
    ),
    refuse(
        "K-SDKCALL",
        "hidden_method",
        "",
        "await macro.requestedAs(id);",
        ErrorCode::Hidden,
    ),
    // rule: K-MODULE
    accept(
        "K-MODULE",
        "data_arguments",
        "",
        "const r = await module.render({ id, count: tasks.length }); const s = r.text;",
        &[],
    ),
    refuse(
        "K-MODULE",
        "sdk_object_argument",
        "",
        "await module.render(task);",
        ErrorCode::ModuleArg,
    ),
    // rule: K-CALL
    accept(
        "K-CALL",
        "typed_helper",
        "async function finish(item: Task, note: string) { await item.rename(note); return item.id; }",
        "const r = await finish(task, 'done');",
        &["Task.rename"],
    ),
    refuse(
        "K-CALL",
        "task_to_an_untyped_parameter",
        "async function finish(item, note: string) { return note; }",
        "await finish(task, 'x');",
        ErrorCode::Arg,
    ),
    refuse(
        "K-CALL",
        "too_many_arguments",
        "function one(a: number) { return a; }",
        "const x = one(1, 2);",
        ErrorCode::Arg,
    ),
    refuse(
        "K-CALL",
        "spread_arguments",
        "function one(a: number) { return a; }",
        "const x = one(...ids);",
        ErrorCode::Arg,
    ),
    refuse(
        "K-CALL",
        "data_called",
        "",
        "const x = ids(1);",
        ErrorCode::Callee,
    ),
    refuse(
        "K-CALL",
        "parenthesized_callee",
        "function one(a: number) { return a; }",
        "const x = (one)(1);",
        ErrorCode::Callee,
    ),
    // rule: K-BUILTIN
    accept(
        "K-BUILTIN",
        "standard_forms",
        "",
        "const all = await Promise.all([task.name(), task.completed()]); const s = JSON.stringify({ ids }, null, 2); const m = Math.max(...[1, 2]); const d = new Date(); const k = Object.keys({ a: 1 }); console.log(s, all);",
        &["Task.completed", "Task.name"],
    ),
    accept(
        "K-BUILTIN",
        "settled_and_from",
        "",
        "const r = await Promise.allSettled(tasks.map((t) => t.name())); const reasons = r.map((x) => String(x.reason)); const copy = Array.from(tasks);",
        &["Task.name"],
    ),
    refuse(
        "K-BUILTIN",
        "stringify_a_task",
        "",
        "const s = JSON.stringify(task);",
        ErrorCode::NotData,
    ),
    refuse(
        "K-BUILTIN",
        "keys_of_a_task",
        "",
        "const k = Object.keys(task);",
        ErrorCode::NotData,
    ),
    // rule: K-DATACALL
    accept(
        "K-DATACALL",
        "string_and_array_methods",
        "",
        "const s = 'a,b'.split(',').map((x) => x.trim()).filter(Boolean).join('-'); const n = ids.findIndex((x) => x === 'a'); const r = ids.reduce((acc, x) => acc + x, ''); const u = 'x'.replace(/x/, (m) => m.toUpperCase());",
        &[],
    ),
    accept(
        "K-DATACALL",
        "map_to_handles",
        "",
        "const handles = ids.map((each) => macro.tasks.byId(each)); await handles[0].delete();",
        &["Task.delete"],
    ),
    refuse(
        "K-DATACALL",
        "not_a_data_method",
        "",
        "const first = ids.first();",
        ErrorCode::NoDataMethod,
    ),
    refuse(
        "K-DATACALL",
        "task_pushed_into_data",
        "",
        "ids.push(task);",
        ErrorCode::Kind,
    ),
    // rule: K-LISTCALL
    accept(
        "K-LISTCALL",
        "list_methods",
        "",
        "const names = await Promise.all(tasks.map((t) => t.name())); const open = tasks.filter((t) => t.id !== id); const one = tasks.find((t) => t.id === id); tasks.push(task); const n = tasks.reduce((sum, t) => sum + 1, 0);",
        &["Task.name"],
    ),
    accept(
        "K-LISTCALL",
        "reduce_keeps_a_numeric_start",
        "",
        "const count = tasks.reduce((n, t) => n + 1, 0); await tasks[count].delete();",
        &["Task.delete"],
    ),
    refuse(
        "K-LISTCALL",
        "reduce_result_must_fit_a_numeric_start",
        "",
        "const count = tasks.reduce((n, t) => t.id, 0);",
        ErrorCode::Arg,
    ),
    refuse(
        "K-LISTCALL",
        "join_of_tasks",
        "",
        "const s = tasks.join(',');",
        ErrorCode::NoMember,
    ),
    refuse(
        "K-LISTCALL",
        "wrong_class_pushed",
        "",
        "tasks.push(channel);",
        ErrorCode::Kind,
    ),
    refuse(
        "K-LISTCALL",
        "mutating_a_tuple",
        "",
        "const pair = [task, channel]; pair.push(task);",
        ErrorCode::NoMember,
    ),
    // rule: K-THEN
    accept(
        "K-THEN",
        "then_and_catch",
        "",
        "const n = await task.name().then((x) => x.trim()).catch(() => null).finally(() => 1);",
        &["Task.name"],
    ),
    refuse(
        "K-THEN",
        "task_or_data",
        "",
        "const n = await task.name().then((x) => task).catch(() => 'none');",
        ErrorCode::Mixed,
    ),
    // rule: K-CALLBACK
    accept(
        "K-CALLBACK",
        "named_function",
        "function label(t: Task) { return t.id; }",
        "const labels = tasks.map(label);",
        &[],
    ),
    accept(
        "K-CALLBACK",
        "annotation_wider_than_supplied",
        "",
        "const ns = tasks.map((t: Task | Channel) => t.id);",
        &[],
    ),
    refuse(
        "K-CALLBACK",
        "annotation_narrower_than_supplied",
        "",
        "const ns = tasks.map((t: string) => t);",
        ErrorCode::Arg,
    ),
    refuse(
        "K-CALLBACK",
        "named_function_of_another_class",
        "function label(t: Channel) { return t.id; }",
        "const labels = tasks.map(label);",
        ErrorCode::Arg,
    ),
];

/// Mutation-testing gaps: each case fails if the check it names is removed.
pub const GAPS: &[Case] = &[
    // rule: K-SDKCALL: spreading into an SDK call.
    accept(
        "K-SDKCALL",
        "spread_of_a_list_of_handles",
        "",
        "await channel.send(...[task.id]); await task.rename(...ids);",
        &["Channel.send", "Task.rename"],
    ),
    refuse(
        "K-SDKCALL",
        "spread_of_a_handle",
        "",
        "await channel.send(...task);",
        ErrorCode::Spread,
    ),
    refuse(
        "K-SDKCALL",
        "spread_of_a_promise",
        "",
        "await channel.send(...task.name());",
        ErrorCode::Spread,
    ),
    // rule: K-CALLBACK: a callback is an arrow or a function name.
    refuse(
        "K-CALLBACK",
        "chosen_function",
        "function f(x: string) { return x; }\nfunction g(x: string) { return x; }",
        "const r = ids.map(flag ? f : g);",
        ErrorCode::NotValue,
    ),
    refuse(
        "K-CALLBACK",
        "data_as_a_callback",
        "",
        "const r = ids.map(id);",
        ErrorCode::Arg,
    ),
];
