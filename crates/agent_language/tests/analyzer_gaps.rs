//! Analyzer cases that pin down kinds the per-rule tests leave loose: each
//! list and data method row's result kind and callback arguments, the
//! promise combinators, `Array.from`, `JSON.stringify`, generic array and
//! stream annotations, fresh literals checked against list, tuple and record
//! parameters, and block scopes. A result kind is observed by what may be
//! done with it next (`[i]` needs a number, `.rename` needs a Task), and a
//! refusal by its rendered diagnostic (a snapshot).

use std::collections::BTreeSet;

use agent_language::{ErrorCode, KindTable, analyze};

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");

/// Names every case may use.
const PRELUDE: &str = "
  const task = macro.tasks.byId('t-1');
  const channel = macro.channels.byId('c-1');
  const tasks = [task, macro.tasks.byId('t-2')];
  const ids = ['a', 'b'];
  const id = 'a';
";

/// What a case expects.
enum Expect {
    /// Accepted with exactly these request-making keys.
    Keys(&'static [&'static str]),
    /// Refused, the first diagnostic with this code.
    Refused(ErrorCode),
}

/// One program: helpers before `main`, statements inside it.
struct Case {
    name: &'static str,
    helpers: &'static str,
    body: &'static str,
    expect: Expect,
}

const fn keys(name: &'static str, body: &'static str, keys: &'static [&'static str]) -> Case {
    Case {
        name,
        helpers: "",
        body,
        expect: Expect::Keys(keys),
    }
}

const fn keys_with(
    name: &'static str,
    helpers: &'static str,
    body: &'static str,
    keys: &'static [&'static str],
) -> Case {
    Case {
        name,
        helpers,
        body,
        expect: Expect::Keys(keys),
    }
}

const fn refused(
    name: &'static str,
    helpers: &'static str,
    body: &'static str,
    code: ErrorCode,
) -> Case {
    Case {
        name,
        helpers,
        body,
        expect: Expect::Refused(code),
    }
}

fn run(cases: &[Case]) {
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    let mut failures = Vec::new();
    for case in cases {
        let src = format!(
            "{}\nexport async function main({{ macro }}: CodeContext) {{{PRELUDE}  {}\n  return {{ data: null }};\n}}\n",
            case.helpers, case.body
        );
        match (&case.expect, analyze(&src, &table)) {
            (Expect::Keys(expected), Ok(analysis)) => {
                let expected: BTreeSet<String> = expected.iter().map(|k| k.to_string()).collect();
                if analysis.methods != expected {
                    failures.push(format!(
                        "{}: keys {:?}, expected {expected:?}",
                        case.name, analysis.methods
                    ));
                }
            }
            (Expect::Keys(_), Err(diagnostics)) => {
                let rendered: String = diagnostics.iter().map(|d| d.render(&src)).collect();
                failures.push(format!("{} refused:\n{rendered}", case.name));
            }
            (Expect::Refused(code), Ok(_)) => {
                failures.push(format!("{} accepted, expected {code}", case.name))
            }
            (Expect::Refused(code), Err(diagnostics)) => {
                let rendered: String = diagnostics.iter().map(|d| d.render(&src)).collect();
                if diagnostics.first().map(|d| d.code) != Some(*code) {
                    failures.push(format!("{}: expected {code}, got:\n{rendered}", case.name));
                    continue;
                }
                insta::assert_snapshot!(case.name, rendered);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// K-LISTCALL: every row's result kind.
const LIST_METHODS: &[Case] = &[
    keys(
        "list_map",
        "const m = tasks.map((t) => t); await m[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_flat_map",
        "const m = tasks.flatMap((t) => [t]); await m[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_slice_and_to_reversed",
        "await tasks.slice(0)[0].rename('x'); await tasks.toReversed()[0].rename('y');",
        &["Task.rename"],
    ),
    keys(
        "list_to_sorted",
        "await tasks.toSorted((p, q) => 0)[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_concat",
        "await tasks.concat([task])[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_at",
        "await tasks.at(0).rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_pop_and_shift",
        "const own: Task[] = [task]; await own.pop().rename('x'); await own.shift().rename('y');",
        &["Task.rename"],
    ),
    keys(
        "list_tests_are_data",
        "if (tasks.some((t) => t.id === id) && tasks.every((t) => t.id !== '') && tasks.includes(task)) { await task.rename('x'); }",
        &["Task.rename"],
    ),
    keys(
        "list_index_methods_are_numbers",
        "await tasks[tasks.findIndex((t) => t.id === id)].rename('a'); await tasks[tasks.findLastIndex((t) => t.id === id)].rename('b'); await tasks[tasks.indexOf(task)].rename('c'); await tasks[tasks.lastIndexOf(task)].rename('d');",
        &["Task.rename"],
    ),
    keys("list_for_each", "tasks.forEach((t) => t.id);", &[]),
    keys(
        "list_splice_sort_reverse",
        "const own: Task[] = [task]; await own.splice(0, 1, task)[0].rename('a'); await own.sort((p, q) => 0)[0].rename('b'); await own.reverse()[0].rename('c');",
        &["Task.rename"],
    ),
    keys(
        "list_push_is_a_number",
        "const own: Task[] = []; const at = own.push(task); await tasks[at].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_flat",
        "const nested = [tasks, tasks]; await nested.flat()[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "list_entries",
        "for (const [i, t] of tasks.entries()) { await tasks[i].rename('x'); await t.delete(); }",
        &["Task.delete", "Task.rename"],
    ),
    keys(
        "list_reduce_keeps_the_initial_kind",
        "const last = tasks.reduce((acc: Task, t) => t, task); await last.rename('x'); const count = tasks.reduce((acc, t) => acc + 1, 0); const total = count + 1;",
        &["Task.rename"],
    ),
    keys(
        "list_filter_boolean",
        "await tasks.filter(Boolean)[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "tuple_reads_as_list_of_the_join",
        "const pair = [task, channel]; await pair.slice(0)[0].delete(); await pair.at(1).delete();",
        &["Channel.delete", "Task.delete"],
    ),
    refused(
        "tuple_cannot_be_mutated",
        "",
        "const pair = [task, channel]; pair.push(task);",
        ErrorCode::NoMember,
    ),
    refused(
        "list_join_of_sdk_objects",
        "",
        "const text = tasks.join(', ');",
        ErrorCode::NoMember,
    ),
    refused(
        "list_callback_gets_the_element_kind",
        "",
        "tasks.map((t: string) => t);",
        ErrorCode::Arg,
    ),
    refused(
        "list_flat_needs_a_list_of_lists",
        "",
        "const f = tasks.flat();",
        ErrorCode::NoMember,
    ),
];

/// K-DATACALL: data methods' result kinds and callbacks.
const DATA_METHODS: &[Case] = &[
    keys(
        "data_push_and_index_of_are_numbers",
        "const arr = [1]; const at = arr.push(2); const first = arr.unshift(0); await tasks[at].rename('a'); await tasks[first].rename('b'); await tasks[ids.indexOf(id)].rename('c'); await tasks[ids.lastIndexOf(id)].rename('d');",
        &["Task.rename"],
    ),
    keys(
        "data_map_to_sdk_objects_is_a_list",
        "const found = ids.map((i) => macro.tasks.byId(i)); await found[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "data_flat_map_to_sdk_objects",
        "const found = ids.flatMap((i) => [macro.tasks.byId(i)]); await found[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "data_find_index_is_a_number",
        "await tasks[ids.findIndex((i) => i === id)].rename('a'); await tasks[ids.findLastIndex((i) => i === id)].rename('b');",
        &["Task.rename"],
    ),
    keys(
        "data_reduce_keeps_the_initial_kind",
        "const kept = ids.reduce((acc: Task, i) => acc, task); await kept.rename('x');",
        &["Task.rename"],
    ),
    keys(
        "data_sort_forms",
        "const a1 = ids.sort(); const a2 = ids.sort((p, q) => 0); const a3 = ids.toSorted();",
        &[],
    ),
    keys_with(
        "data_replace_with_callbacks",
        "function up(m: string) { return m.toUpperCase(); }",
        "const a1 = id.replace(/a/, (m) => m.toUpperCase()); const a2 = id.replaceAll('a', up); const a3 = id.replace('a', 'b');",
        &[],
    ),
    keys("data_for_each", "ids.forEach((i, k, all) => i);", &[]),
    refused(
        "data_replace_callback_returns_data",
        "",
        "const r = id.replace(/a/, (m) => macro.tasks.byId(m));",
        ErrorCode::NotData,
    ),
    refused(
        "data_method_takes_data",
        "",
        "const r = ids.includes(task);",
        ErrorCode::NotData,
    ),
    refused(
        "data_unknown_method",
        "",
        "const r = ids.first();",
        ErrorCode::NoDataMethod,
    ),
    refused(
        "data_reduce_result_must_fit",
        "",
        "const r = ids.reduce((acc: Task, i) => i, task);",
        ErrorCode::Arg,
    ),
];

/// K-BUILTIN: promise combinators, `Array.from`, `JSON.stringify`.
const BUILTINS: &[Case] = &[
    keys(
        "promise_all_of_data",
        "const r = await Promise.all(ids); const n = r.length;",
        &[],
    ),
    keys(
        "promise_all_of_a_tuple",
        "const [t, c] = await Promise.all([macro.tasks.create({ name: 'x' }), macro.channels.create({ name: 'y' })]); await t.rename('x'); await c.delete();",
        &[
            "Channel.delete",
            "Task.rename",
            "channels.create",
            "tasks.create",
        ],
    ),
    keys(
        "promise_all_of_a_list",
        "const made = await Promise.all(ids.map((i) => macro.tasks.create({ name: i }))); await made[0].rename('x');",
        &["Task.rename", "tasks.create"],
    ),
    keys(
        "promise_all_settled_of_a_tuple",
        "const s = await Promise.allSettled([macro.tasks.create({ name: 'x' }), macro.channels.create({ name: 'y' })]); await s[0].value.rename('x'); await s[1].value.delete(); const why = String(s[0].reason);",
        &[
            "Channel.delete",
            "Task.rename",
            "channels.create",
            "tasks.create",
        ],
    ),
    keys(
        "promise_all_settled_of_a_list",
        "const s = await Promise.allSettled(ids.map((i) => macro.tasks.create({ name: i }))); await s[0].value.rename('x');",
        &["Task.rename", "tasks.create"],
    ),
    keys(
        "promise_all_settled_of_data",
        "const s = await Promise.allSettled(ids); const status = s[0].status;",
        &[],
    ),
    keys(
        "promise_race_and_any",
        "const first = await Promise.race([macro.tasks.create({ name: 'x' })]); await first.rename('x'); const any = await Promise.any([macro.tasks.create({ name: 'y' })]); await any.delete();",
        &["Task.delete", "Task.rename", "tasks.create"],
    ),
    keys(
        "array_from_data",
        "const copy = Array.from(ids); const n = copy.length;",
        &[],
    ),
    keys(
        "array_from_a_list",
        "await Array.from(tasks)[0].rename('x');",
        &["Task.rename"],
    ),
    keys(
        "array_from_with_a_mapper",
        "const found = Array.from(ids, (i) => macro.tasks.byId(i)); await found[0].rename('x'); const lengths = Array.from(ids, (i, k) => k); const n = lengths.length;",
        &["Task.rename"],
    ),
    keys(
        "json_stringify_forms",
        "const a1 = JSON.stringify(ids); const a2 = JSON.stringify(ids, null, 2);",
        &[],
    ),
    refused(
        "json_stringify_of_an_sdk_object",
        "",
        "const text = JSON.stringify(task);",
        ErrorCode::NotData,
    ),
    refused(
        "array_from_mapper_needs_data_source",
        "",
        "const found = Array.from(tasks, (t) => t);",
        ErrorCode::NotData,
    ),
];

/// K-ANNOT generics, fresh literals against parameters, block scopes.
const ANNOTATIONS_AND_LITERALS: &[Case] = &[
    keys(
        "array_and_readonly_array_annotations",
        "const a1: Array<Task> = [task]; await a1[0].rename('x'); const a2: ReadonlyArray<Task> = [task]; await a2[0].delete();",
        &["Task.delete", "Task.rename"],
    ),
    keys_with(
        "async_iterable_annotation",
        "async function each(found: AsyncIterable<Task>) { for await (const t of found) { await t.rename('x'); } }",
        "await each(macro.tasks.search('x'));",
        &["Task.rename", "tasks.search"],
    ),
    keys_with(
        "fresh_list_against_a_list_parameter",
        "async function rename(all: Task[]) { await all[0].rename('x'); }",
        "await rename([task, macro.tasks.byId('t-3')]);",
        &["Task.rename"],
    ),
    keys_with(
        "fresh_tuple_against_a_tuple_parameter",
        "async function both(pair: [Task, Channel]) { await pair[0].rename('x'); await pair[1].delete(); }",
        "await both([task, channel]);",
        &["Channel.delete", "Task.rename"],
    ),
    keys_with(
        "fresh_record_against_a_record_parameter",
        "async function named(r: { t: Task; note: string }) { await r.t.rename(r.note); }",
        "await named({ t: task, note: 'x', extra: 1 });",
        &["Task.rename"],
    ),
    keys(
        "fresh_literals_assigned_to_annotated_lets",
        "let all: Task[] = []; all = [task]; let r: { t: Task } = { t: task }; r = { t: macro.tasks.byId('t-3') }; await all[0].rename('x'); await r.t.delete();",
        &["Task.delete", "Task.rename"],
    ),
    keys(
        "inner_block_shadowing_ends_with_the_block",
        "const x = task; { const x = channel; await x.delete(); } await x.rename('y');",
        &["Channel.delete", "Task.rename"],
    ),
    refused(
        "fresh_list_with_a_wrong_element",
        "async function rename(all: Task[]) { await all[0].rename('x'); }",
        "await rename([task, channel]);",
        ErrorCode::Arg,
    ),
    refused(
        "fresh_tuple_in_the_wrong_order",
        "async function both(pair: [Task, Channel]) { await pair[1].delete(); }",
        "await both([channel, task]);",
        ErrorCode::Arg,
    ),
    refused(
        "fresh_tuple_of_the_wrong_length",
        "async function both(pair: [Task, Channel]) { await pair[1].delete(); }",
        "await both([task]);",
        ErrorCode::Arg,
    ),
    refused(
        "fresh_record_with_a_wrong_field",
        "async function named(r: { t: Task; note: string }) { await r.t.rename(r.note); }",
        "await named({ t: channel, note: 'x' });",
        ErrorCode::Arg,
    ),
    refused(
        "fresh_record_with_sdk_object_in_an_unlisted_field",
        "async function named(r: { t: Task }) { await r.t.rename('x'); }",
        "await named({ t: task, other: channel });",
        ErrorCode::Arg,
    ),
    refused(
        "fresh_list_assigned_with_a_wrong_element",
        "",
        "let all: Task[] = []; all = [channel];",
        ErrorCode::Kind,
    ),
    refused(
        "fresh_record_assigned_with_a_wrong_field",
        "",
        "let r: { t: Task } = { t: task }; r = { t: channel };",
        ErrorCode::Kind,
    ),
    refused(
        "shared_list_is_not_fresh",
        "async function rename(all: (Task | Channel)[]) { await all[0].delete(); }",
        "await rename(tasks);",
        ErrorCode::Arg,
    ),
];

#[test]
fn list_methods() {
    run(LIST_METHODS);
}

#[test]
fn data_methods() {
    run(DATA_METHODS);
}

#[test]
fn builtins() {
    run(BUILTINS);
}

#[test]
fn annotations_literals_and_scopes() {
    run(ANNOTATIONS_AND_LITERALS);
}
