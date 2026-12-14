//! Section 7's analyzer messages, reproduced: each program puts the refused
//! construct where the spec's sample has it, and the rendered diagnostic
//! matches the sample's text exactly where the text does not depend on more
//! than the program shows (a `write` line that names arguments or curated
//! member lists is checked by the rule snapshots instead).
//!
//! Some samples' headers disagree with their own carets (E-HIDDEN, E-KIND,
//! E-ARG, E-KEY, E-RAW, E-FN, E-SDKARG, E-NODATAMETHOD), and two samples'
//! carets run one character past the expression (E-MIXED takes the `;`, E-FN
//! a `)`). These tests check the column and carets of the expression itself.

use agent_language::{KindTable, analyze};

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");
const MINIMAL_TABLE: &str = include_str!("fixtures/tables/minimal.json");

fn render(src: &str, table: &str) -> String {
    let table = KindTable::from_json(table).unwrap();
    match analyze(src, &table) {
        Ok(_) => panic!("accepted:\n{src}"),
        Err(diagnostics) => diagnostics.first().unwrap().render(src),
    }
}

/// Asserts the rendered diagnostic has every one of these lines.
fn assert_lines(rendered: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            rendered.lines().any(|got| got == *line),
            "missing {line:?} in\n{rendered}"
        );
    }
}

#[test]
fn e_uncalled() {
    let src = "// Reuse a method.\nexport async function main({ macro }: CodeContext) {\n  const create = macro.tasks.create;\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-UNCALLED] 3:30",
            "      const create = macro.tasks.create;",
            "                                 ^^^^^^",
            "found: `tasks.create` read without being called",
            "why:   every SDK call must be written as `object.method(…)` so its permission can be checked before the program runs",
        ],
    );
}

#[test]
fn e_index() {
    let src = "export async function main({ macro }: CodeContext) {\n  const name = 'x';\n  await macro['tasks'].create({ name });\n  return { data: null };\n}\n";
    assert_eq!(
        render(src, SDK_TABLE),
        "error[E-INDEX] 3:9\n      await macro['tasks'].create({ name });\n            ^^^^^^^^^^^^^^\nfound: `[…]` on an SDK object (`macro`)\nwhy:   SDK members are named with a dot so every call is visible\nwrite: macro.tasks\n"
    );
}

#[test]
fn e_hidden() {
    let src = "// x\nexport async function main({ macro }: CodeContext) {\n  const client = macro._client;\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-HIDDEN] 3:24",
            "      const client = macro._client;",
            "                           ^^^^^^^",
            "found: `_client`, an internal member of `macro`",
            "why:   only the public SDK is available",
        ],
    );
}

#[test]
fn e_nomember() {
    let src = "export async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n  const done = true;\n  // Mark it.\n  if (done) {\n    await task.setStatus('done');\n  }\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, MINIMAL_TABLE),
        &[
            "error[E-NOMEMBER] 6:16",
            "        await task.setStatus('done');",
            "                   ^^^^^^^^^",
            "found: `setStatus`, which a Task does not have",
            "why:   the call cannot be matched to an SDK method",
        ],
    );
}

#[test]
fn e_kind() {
    let src = "export async function main({ macro }: CodeContext) {\n  const results = [];\n  const task = macro.tasks.byId('t');\n  const id = task.id;\n  const name = 'n';\n  for (const n of [1]) {\n    results.push({ id, name });\n    const k = n;\n    results.push(task);\n  }\n  return { data: { results } };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-KIND] 9:18",
            "        results.push(task);",
            "                     ^^^^",
            "found: a Task pushed into `results`, which holds plain data (decided at 7:5, where `{ id, name }` was pushed)",
            "why:   an array holds SDK objects or plain data, not both",
            "write: push the data you need (`results.push({ id: task.id })`), or use a second array for tasks: `const tasks: Task[] = [];`",
        ],
    );
}

#[test]
fn e_arg() {
    let src = "// Finish a task.\n\nconst finish = async (item, note: string) => { return note; };\n\n\n\n\n\n\n\nexport async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n  // Done.\n  await finish(task, 'done');\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-ARG] 14:16",
            "      await finish(task, 'done');",
            "                   ^^^^",
            "found: a Task passed to `finish`, whose first parameter `item` has no type and so is plain data (declared at 3:23)",
            "why:   a parameter's type tells the checker what it holds",
        ],
    );
}

#[test]
fn e_mixed() {
    let src = "export async function main({ macro }: CodeContext) {\n  const id = 'x';\n  const isTask = id.length > 0;\n\n\n\n  // Pick one.\n  const target = isTask ? macro.tasks.byId(id) : 'none';\n  return { data: null };\n}\n";
    assert_eq!(
        render(src, SDK_TABLE),
        "error[E-MIXED] 8:18\n      const target = isTask ? macro.tasks.byId(id) : 'none';\n                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nfound: a value that is a Task on one branch and plain data on the other\nwhy:   a value is an SDK object or plain data, never either\nwrite: use `null` for \"nothing\" (`isTask ? macro.tasks.byId(id) : null`) and test it with `if (target)`\n"
    );
}

#[test]
fn e_key() {
    let src = "export async function main({ macro }: CodeContext) {\n  const counts = { open: 1 };\n  const statuses = ['open'];\n  for (const status of statuses) {\n\n\n    const seen = counts[status];\n  }\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-KEY] 7:25",
            "        const seen = counts[status];",
            "                            ^^^^^^",
            "found: `[status]` with a key that is not a number",
            "why:   a computed key could name a built-in member such as `constructor`, so data is read by fixed name or numeric index",
        ],
    );
}

#[test]
fn e_raw() {
    let src = "export async function main({ macro }: CodeContext) {\n  const trigger = { at: 'x' };\n\n\n  const when = { at: trigger.at };\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-RAW] 5:30",
            "      const when = { at: trigger.at };",
            "                                 ^^",
            "found: `.at` read as a value; `at` is also a built-in method of strings and arrays",
            "why:   on a string or array this expression would be a function, and data must never hold one",
            "write: String(trigger.at)   (or Number(…), a template `${trigger.at}`, or a comparison)",
        ],
    );
}

#[test]
fn e_result() {
    let src = "export async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n\n\n\n\n\n\n\n\n\n  return { data: task };\n}\n";
    assert_eq!(
        render(src, SDK_TABLE),
        "error[E-RESULT] 12:18\n      return { data: task };\n                     ^^^^\nfound: a Task in `data`\nwhy:   `data` is plain JSON for you to read; an SDK object is not\nwrite: return { data: { id: task.id, name: await task.name(), url: task.webUrl() } };\n"
    );
}

#[test]
fn e_modulearg() {
    let src = "export async function main({ macro, module }: CodeContext) {\n  const doc = macro.documents.byId('d');\n\n\n\n  const text = await module.render(doc);\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-MODULEARG] 6:36",
            "      const text = await module.render(doc);",
            "                                       ^^^",
            "found: a Document passed to `module.render`",
            "why:   the module has no Macro access; only plain data crosses",
        ],
    );
}

#[test]
fn e_fn() {
    let src = "async function retry(step: number) { return step; }\nexport async function main({ macro }: CodeContext) {\n  const name = 'x';\n  const result = await retry(() => macro.tasks.create({ name }));\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-FN] 4:30",
            "      const result = await retry(() => macro.tasks.create({ name }));",
            "                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
            "found: a function passed to `retry`",
            "why:   functions can be called by name or given to built-in methods (`map`, `filter`, `then`, …), not stored or passed on",
        ],
    );
}

#[test]
fn e_float() {
    let src = "export async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n  const title = 'x';\n  const go = true;\n\n\n  if (go) {\n    task.rename(title);\n  }\n  return { data: null };\n}\n";
    assert_eq!(
        render(src, SDK_TABLE),
        "error[E-FLOAT] 8:5\n        task.rename(title);\n        ^^^^^^^^^^^^^^^^^^\nfound: `Task.rename` started and not awaited\nwhy:   every started call must finish before main returns\nwrite: await task.rename(title);\n"
    );
}

#[test]
fn e_sdkarg() {
    let src = "export async function main({ macro }: CodeContext) {\n  const id = 'c';\n  const doc = macro.documents.byId('d');\n\n  await macro.channels.byId(id).send(doc.name());\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-SDKARG] 5:38",
            "      await macro.channels.byId(id).send(doc.name());",
            "                                         ^^^^^^^^^^",
            "found: a promise passed to `Channel.send`",
            "why:   SDK methods take data and SDK objects",
            "write: await it first: `.send(await doc.name())`",
        ],
    );
}

#[test]
fn e_spread() {
    let src = "export async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n\n\n\n  const copy = { ...task, extra: 1 };\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-SPREAD] 6:21",
            "      const copy = { ...task, extra: 1 };",
            "                        ^^^^",
            "found: `...` on a Task",
            "why:   spreading an SDK object copies its internals, not its fields",
        ],
    );
}

#[test]
fn e_nodatamethod() {
    let src = "export async function main({ macro }: CodeContext) {\n  const names = ['a'];\n\n\n\n\n  const first = names.first();\n  return { data: null };\n}\n";
    assert_lines(
        &render(src, SDK_TABLE),
        &[
            "error[E-NODATAMETHOD] 7:23",
            "      const first = names.first();",
            "                          ^^^^^",
            "found: `first` called on plain data",
            "why:   it is not one of the built-in string, array, Map, Set or Date methods",
        ],
    );
}

#[test]
fn e_nodatamethod_names_the_sdk_class_of_a_method_called_on_data() {
    let src = "export async function main({ macro }: CodeContext) {\n  const raw = JSON.parse('{}');\n  await raw.archive();\n  return { data: null };\n}\n";
    let rendered = render(src, SDK_TABLE);
    assert_lines(&rendered, &["error[E-NODATAMETHOD] 3:13"]);
    assert!(
        rendered.contains("found: `archive`, a method of an AgentSession or an EmailThread,")
            && rendered.contains("called on `raw`, which is plain data here")
            && rendered.contains("get it again with the namespace's `byId`")
            && !rendered.contains("raw[0]"),
        "{rendered}"
    );
}

#[test]
fn e_typeargs_on_an_async_arrow() {
    let src = "export async function main({ macro }: CodeContext) {\n  const take = async <T>(items: T[], n: number) => items.slice(0, n);\n  return { data: null };\n}\n";
    let rendered = render(src, SDK_TABLE);
    assert_lines(
        &rendered,
        &[
            "error[E-TYPEARGS] 2:22",
            "found: type parameters `<T>` on an arrow function",
            "why:   it is not part of this language",
        ],
    );
}

#[test]
fn e_arrowtype_on_a_type_predicate() {
    let src = "export async function main({ macro }: CodeContext) {\n  const items = [{ type: 'document' }];\n  const docs = items.filter((item): item is { type: string } => item.type === 'document');\n  return { data: docs };\n}\n";
    let rendered = render(src, SDK_TABLE);
    assert_lines(
        &rendered,
        &[
            "error[E-ARROWTYPE] 3:35",
            "found: a type predicate `x is T` as an arrow function's result type",
            "write: drop it and keep the test: `.filter((item) => item.type === 'document')`",
        ],
    );
}

#[test]
fn e_unknown() {
    let src = "export async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n  try {\n    await task.delete();\n  } catch (error) {\n\n\n\n\n    const body = error.response;\n  }\n  return { data: null };\n}\n";
    assert_eq!(
        render(src, MINIMAL_TABLE),
        "error[E-UNKNOWN] 10:24\n        const body = error.response;\n                           ^^^^^^^^\nfound: `.response` on a caught value\nwhy:   what was thrown is not known; only `message`, `name`, `stack`, `status` and `data` can be read\nwrite: error instanceof Error ? error.message : String(error)\n"
    );
}

/// Fuzz find (analyze_structured): a promise method called with no callback
/// was refused with a default span (line 0, column 0) and a message about too
/// many arguments.
#[test]
fn promise_method_without_a_callback_points_at_the_call() {
    for call in ["then()", "catch()", "finally()"] {
        let src = format!(
            "export async function main({{ module }}: CodeContext) {{\n  await module.list().{call};\n  return {{ data: null }};\n}}\n"
        );
        let table = KindTable::from_json(SDK_TABLE).unwrap();
        let diagnostics = analyze(&src, &table).unwrap_err();
        let span = diagnostics[0].span;
        assert_eq!(span.line, 2, "{call}: {}", diagnostics[0].render(&src));
        assert!(span.start > 0 && span.end <= src.len(), "{call}: {span:?}");
    }
}

/// No refusal points nowhere: every analyzer diagnostic for a missing
/// argument carries the method's span.
#[test]
fn missing_arguments_point_at_the_method() {
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    for call in [
        "Promise.all()",
        "JSON.stringify()",
        "Array.from()",
        "ids.reduce()",
        "ids.map()",
        "list.find()",
        "list.reduce()",
        "list.filter()",
        "list.toSorted(1, 2)",
    ] {
        let src = format!(
            "export async function main({{ macro }}: CodeContext) {{\n  const ids = ['a'];\n  const list = [macro.tasks.byId('t')];\n  const r = {call};\n  return {{ data: null }};\n}}\n"
        );
        let diagnostics = analyze(&src, &table).unwrap_err();
        for diagnostic in &diagnostics {
            assert_eq!(
                diagnostic.span.line,
                4,
                "{call}: {}",
                diagnostic.render(&src)
            );
            assert!(
                diagnostic.span.col > 1,
                "{call}: {}",
                diagnostic.render(&src)
            );
        }
    }
}

/// A refused argument refuses the call: its result does not go on to cause
/// a second diagnostic.
#[test]
fn a_refused_argument_poisons_the_call_result() {
    let src = "async function finish(item: string) { return item; }\nexport async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n  const r = finish(task);\n  const n = r.length;\n  return { data: null };\n}\n";
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    let codes: Vec<String> = analyze(src, &table)
        .unwrap_err()
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E-ARG"]);
}

/// Words in messages that depend on the kinds involved.
#[test]
fn messages_name_what_they_found() {
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    let cases = [
        ("await task.renam('x');", "Did you mean `rename`?"),
        (
            "const x: Task | Channel = task; await x.nothing();",
            "`nothing`, which none of Channel, Task has",
        ),
        (
            "const x: Task | Channel = task; await x.nothing();",
            "a Channel or Task has:",
        ),
        ("await untyped(tasks);", "a list of Tasks passed to"),
        (
            "await untyped([tasks, tasks]);",
            "a list of lists passed to",
        ),
        (
            "await untyped(tasks.map((t) => t.name()));",
            "a list of promises passed to",
        ),
        (
            "await untyped([{ t: task }, { t: task }]);",
            "a list of objects holding SDK objects",
        ),
        (
            "const all: (Task | Channel)[] = [...tasks]; await untyped(all);",
            "a list of Channels or Tasks",
        ),
        (
            "await channel.send(macro.tasks.byId('a-very-long-identifier-to-make-the-quote-longer-than-sixty').name());",
            "…",
        ),
        (
            "await channel.send(task.name());",
            "await it first: `.send(await task.name())`",
        ),
        (
            "await channel.send(macro.tasks.search('x'));",
            "collect it first",
        ),
        (
            "const n = macro.tasks.search('x').length;",
            "a stream is only iterated with `for await`",
        ),
        (
            "const n = null.length;",
            "`null` and `undefined` have no members",
        ),
        (
            "const r = { t: task }; const v = r[0];",
            "read its fields by name",
        ),
    ];

    for (body, expected) in cases {
        let src = format!(
            "async function untyped(x) {{ return 1; }}\nexport async function main({{ macro }}: CodeContext) {{\n  const task = macro.tasks.byId('t');\n  const channel = macro.channels.byId('c');\n  const tasks = [task, task];\n  {body}\n  return {{ data: null }};\n}}\n"
        );
        let rendered: String = analyze(&src, &table)
            .unwrap_err()
            .iter()
            .map(|d| d.render(&src))
            .collect();
        assert!(
            rendered.contains(expected),
            "{body}: missing {expected:?} in\n{rendered}"
        );
    }
}
