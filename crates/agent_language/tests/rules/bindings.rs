//! Names and bindings: K-NAME, K-CTX, K-BIND, K-BIND-T, K-PENDING, K-ASSIGN,
//! K-ASSIGN-M, K-DESTRUCT.

use agent_language::ErrorCode;

use super::{Case, Expect, Table, accept, refuse};

pub const CASES: &[Case] = &[
    // rule: K-NAME
    accept("K-NAME", "binding_holds_its_kind", "", "const t = task; await t.rename('x');", &["Task.rename"]),
    accept("K-NAME", "values_of_the_builtins", "", "const a = undefined; const b = NaN; const c = Infinity;", &[]),
    refuse("K-NAME", "function_as_a_value", "function helper() { return 1; }", "const g = helper;", ErrorCode::NotValue),
    refuse("K-NAME", "module_as_a_value", "", "const m = module;", ErrorCode::NotValue),
    // rule: K-CTX
    accept("K-CTX", "session_and_execution", "", "const s = session.id; await execution.views.present({ widgets: [] });", &["CodeExecution.views.present"]),
    Case {
        rule: "K-CTX",
        name: "macro_only",
        helpers: "",
        body: "await macro.tasks.create({ name: 'x' });",
        table: Table::Minimal,
        expect: Expect::Accepted(&["tasks.create"]),
    },
    Case {
        rule: "K-CTX",
        name: "name_the_run_does_not_have",
        helpers: "",
        body: "const s = session.id;",
        table: Table::MinimalWithSession,
        expect: Expect::Refused(ErrorCode::Context),
    },
    // rule: K-BIND
    accept("K-BIND", "const_and_let", "", "const n = await task.name(); let count = 0; count += 1; const s = n.trim();", &["Task.name"]),
    accept("K-BIND", "counting_let_indexes", "", "let i = 0; i++; const t = tasks[i]; await t.rename('x');", &["Task.rename"]),
    accept("K-BIND", "raw_const", "", "const v = 'abc'.at; const s = String(v);", &[]),
    refuse("K-BIND", "let_written_with_data_is_not_an_index", "", "let i = 0; i = Number('1') + id.length; const t = tasks[i];", ErrorCode::Key),
    refuse("K-BIND", "raw_let", "", "let r = 'abc'.at;", ErrorCode::Raw),
    // rule: K-BIND-T
    accept("K-BIND-T", "annotated_empty_start", "", "const xs: Task[] = []; xs.push(task); await xs[0].rename('x');", &["Task.rename"]),
    accept("K-BIND-T", "nullable_handle", "", "let found: Task | null = null; found = task; if (found) { await found.delete(); }", &["Task.delete"]),
    accept("K-BIND-T", "fresh_literal_of_a_union", "", "const all: (Task | Channel)[] = [...tasks, channel];", &[]),
    refuse("K-BIND-T", "data_as_a_task", "", "const t: Task = 'x';", ErrorCode::Mixed),
    refuse("K-BIND-T", "shared_list_widened", "", "const all: (Task | Channel)[] = tasks;", ErrorCode::Mixed),
    // rule: K-PENDING
    accept("K-PENDING", "first_push_decides", "", "const out = []; out.push(task); await out[0].delete();", &["Task.delete"]),
    accept("K-PENDING", "first_assignment_decides", "", "let last = null; for (const t of tasks) { last = t; } if (last) { await last.rename('x'); }", &["Task.rename"]),
    accept("K-PENDING", "length_and_equality_leave_it_pending", "", "const out = []; if (out.length === 0 && out !== null) { out.push({ id }); }", &[]),
    refuse("K-PENDING", "data_then_a_task", "", "const out = []; out.push({ id }); out.push(task);", ErrorCode::Kind),
    refuse("K-PENDING", "assigned_data_then_a_task", "", "let x = null; x = 'a'; x = task;", ErrorCode::Kind),
    // rule: K-ASSIGN
    accept("K-ASSIGN", "let_rewritten", "", "let n = 1; n = 2; n += 3; let t = task; t = macro.tasks.byId('t-3');", &[]),
    refuse("K-ASSIGN", "another_kind", "", "let n = 'a'; n = task;", ErrorCode::Kind),
    refuse("K-ASSIGN", "const_rewritten", "", "const c = 1; c = 2;", ErrorCode::Assign),
    refuse("K-ASSIGN", "arithmetic_on_a_task", "", "let t = task; t += 1;", ErrorCode::NotData),
    // rule: K-ASSIGN-M
    accept("K-ASSIGN-M", "data_members", "", "const o = { a: 1 }; o.a = 2; const k = 'b'; o[k] = 3;", &[]),
    accept("K-ASSIGN-M", "list_element", "", "const xs: Task[] = []; xs[0] = task;", &[]),
    accept("K-ASSIGN-M", "record_field", "", "const r = { owner: task, n: 1 }; r.owner = macro.tasks.byId('t-3'); r.n = 2;", &[]),
    refuse("K-ASSIGN-M", "member_of_an_sdk_object", "", "task.note = 'x';", ErrorCode::Assign),
    refuse("K-ASSIGN-M", "sdk_object_into_data", "", "const o = { a: 1 }; o.a = task;", ErrorCode::NotData),
    refuse("K-ASSIGN-M", "wrong_class_into_a_list", "", "const xs: Task[] = []; xs[0] = channel;", ErrorCode::Kind),
    // rule: K-DESTRUCT
    accept("K-DESTRUCT", "namespace_from_macro", "", "const { tasks: taskList } = macro; const t = await taskList.create({ name: 'x' });", &["tasks.create"]),
    accept("K-DESTRUCT", "first_and_rest", "", "const [first, ...rest] = tasks; await first.rename('x'); const n = rest.length;", &["Task.rename"]),
    accept("K-DESTRUCT", "data_with_defaults", "", "const { a = 1, b: { c } } = { a: 2, b: { c: 3 } }; const [x, y = 0] = ids;", &[]),
    refuse("K-DESTRUCT", "method_destructured", "", "const { create } = macro.tasks;", ErrorCode::Uncalled),
    refuse("K-DESTRUCT", "array_pattern_on_a_task", "", "const [a] = task;", ErrorCode::Index),
    refuse("K-DESTRUCT", "rest_of_a_task", "", "const { ...rest } = task;", ErrorCode::Spread),
];
