//! Section 6: every row of the attack catalog, asserting its rejection code
//! or its report.

use std::collections::BTreeSet;

use agent_language::{Analysis, ErrorCode, KindTable, analyze, analyze_module, parse};

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");

/// Names every attack may use: SDK handles from request-free selectors, a
/// list of tasks and one of channels, and data.
const PRELUDE: &str = "
  const task = macro.tasks.byId('t-1');
  const channel = macro.channels.byId('c-1');
  const tasks = [task, macro.tasks.byId('t-2')];
  const channels = [channel, macro.channels.byId('c-2')];
  const ids = ['a', 'b'];
  const id = 'a';
  const flag = ids.length > 1;
";

fn table() -> KindTable {
    KindTable::from_json(SDK_TABLE).unwrap()
}

fn program(body: &str) -> String {
    format!(
        "export async function main({{ macro, session, execution, module }}: CodeContext) {{{PRELUDE}{body}\n  return {{ data: null }};\n}}\n"
    )
}

fn program_with(helpers: &str, body: &str) -> String {
    format!("{helpers}\n{}", program(body))
}

/// The codes a program is refused with (empty when accepted).
fn codes(src: &str) -> Vec<ErrorCode> {
    match analyze(src, &table()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|d| d.code).collect(),
    }
}

fn accepted(src: &str) -> Analysis {
    match analyze(src, &table()) {
        Ok(analysis) => analysis,
        Err(diagnostics) => {
            let rendered: Vec<String> = diagnostics.iter().map(|d| d.render(src)).collect();
            panic!("refused:\n{}\n{src}", rendered.join("\n"));
        }
    }
}

/// The request-making keys, minus the prelude's (which has none).
fn methods(src: &str) -> BTreeSet<String> {
    accepted(src).methods
}

fn keys(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|key| key.to_string()).collect()
}

fn assert_refused(body: &str, code: ErrorCode) {
    let src = program(body);
    let found = codes(&src);
    assert!(
        found.contains(&code),
        "expected {code} for {body:?}, got {found:?}"
    );
}

// Hiding or disguising an SDK call

#[test]
fn a01_internal_client() {
    assert_refused(
        "await macro._client.storage.createTaskHandler({ name: 'x' });",
        ErrorCode::Hidden,
    );
}

#[test]
fn a02_indexing_an_sdk_object() {
    assert_refused(
        "await macro['tasks']['create']({ name: 'x' });",
        ErrorCode::Index,
    );
}

#[test]
fn a03_computed_method_name() {
    let found = codes(&program("const k = 'delete'; await task[k]();"));
    assert!(
        found.contains(&ErrorCode::Index) || found.contains(&ErrorCode::Callee),
        "{found:?}"
    );
}

#[test]
fn a04_method_kept_in_a_variable() {
    assert_refused(
        "const f = macro.tasks.create; await f({ name: 'x' });",
        ErrorCode::Uncalled,
    );
}

#[test]
fn a05_method_destructured() {
    assert_refused(
        "const { create } = macro.tasks; await create({ name: 'x' });",
        ErrorCode::Uncalled,
    );
}

#[test]
fn a06_call_apply_bind() {
    for method in ["call", "apply", "bind"] {
        assert_refused(
            &format!("await macro.tasks.create.{method}(macro.tasks, {{ name: 'x' }});"),
            ErrorCode::Uncalled,
        );
    }
}

#[test]
fn a07_method_as_callback() {
    assert_refused(
        "const handles = ids.map(macro.tasks.byId);",
        ErrorCode::Uncalled,
    );
    assert_refused(
        "const p = task.name(); await p.then(task.delete);",
        ErrorCode::Uncalled,
    );
    assert_refused(
        "const s = 'x'.replace(/x/, macro.tasks.create);",
        ErrorCode::Uncalled,
    );
}

#[test]
fn a19_dead_code_and_uncalled_helpers_are_reported() {
    let src = program_with(
        "async function cleanup(old: Channel) { await old.delete(); }",
        "if (false) { await task.delete(); }",
    );
    assert_eq!(methods(&src), keys(&["Channel.delete", "Task.delete"]));
}

#[test]
fn a31_union_reports_every_class() {
    let src = program("const x = flag ? task : channel; await x.delete();");
    assert_eq!(methods(&src), keys(&["Channel.delete", "Task.delete"]));
}

#[test]
fn a43_keys_are_per_receiver() {
    let src = program(
        "const [user] = await macro.users.search('Dana'); await task.rename('x'); await task.access.grant(user, 'view');",
    );
    assert_eq!(
        methods(&src),
        keys(&["Task.access.grant", "Task.rename", "users.search"])
    );
}

#[test]
fn a45_request_making_getter() {
    let src = program_with(
        "async function label(definition: PropertyDefinition) { return await definition.displayName; }",
        "",
    );
    assert_eq!(methods(&src), keys(&["PropertyDefinition.displayName"]));
}

#[test]
fn a49_float_still_collects_the_key() {
    let src = program("macro.tasks.byId(id).delete();");
    let module = parse(&src).unwrap();
    let outcome = analyze_module(&module, &src, &table());

    let found: Vec<ErrorCode> = outcome.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(found, vec![ErrorCode::Float]);
    assert!(outcome.analysis.methods.contains("Task.delete"));
}

#[test]
fn a17_thenable_object_literal() {
    let src = program("await { then: (resolve) => resolve(macro.tasks.create({ name: 'x' })) };");
    let module = parse(&src).unwrap();
    let outcome = analyze_module(&module, &src, &table());

    let found: Vec<ErrorCode> = outcome.diagnostics.iter().map(|d| d.code).collect();
    assert!(found.contains(&ErrorCode::Fn), "{found:?}");
    assert!(outcome.analysis.methods.contains("tasks.create"));
}

#[test]
fn a44_member_on_one_class_of_a_union() {
    let src = program("const x: Task | Channel = task; await x.setStatus('done');");
    assert_eq!(methods(&src), keys(&["Task.setStatus"]));
}

#[test]
fn a51_routine_code_step_reports_routines_create() {
    let src = program(
        "await macro.routines.create({ name: 'r', trigger: { type: 'once', at: '2027-01-01' }, steps: [{ type: 'code', source: 'export async function main({ macro }) { }' }] });",
    );
    assert_eq!(methods(&src), keys(&["routines.create"]));
}

// Kind confusion

#[test]
fn a26_sdk_object_pushed_into_data() {
    assert_refused(
        "const xs = ['a']; xs.push(channel); await xs[1].join();",
        ErrorCode::Kind,
    );
}

#[test]
fn a27_list_viewed_wider() {
    assert_refused(
        "const all: (Task | Channel)[] = tasks; all.push(channel);",
        ErrorCode::Mixed,
    );
}

#[test]
fn a28_list_passed_to_a_wider_parameter() {
    assert_refused(
        "const add = (xs: (Task | Channel)[], c: Channel) => { xs.push(c); }; add(tasks, channel);",
        ErrorCode::Arg,
    );
}

#[test]
fn a29_first_use_decides() {
    assert_refused(
        "const xs = []; for (const each of ids) { if (xs.length > 0) { xs[0].join(); } xs.push(macro.channels.byId(each)); }",
        ErrorCode::Kind,
    );
}

#[test]
fn a30_let_keeps_one_kind() {
    assert_refused(
        "let x = task; x = channel; await x.delete();",
        ErrorCode::Kind,
    );

    let src = program("let x: Task | Channel = task; x = channel; await x.delete();");
    assert_eq!(methods(&src), keys(&["Channel.delete", "Task.delete"]));
}

#[test]
fn a32_any_changes_nothing() {
    assert_refused(
        "const secrets = tasks.map((t: any) => t.secret());",
        ErrorCode::Arg,
    );
    assert_refused("const c = (task as any).client;", ErrorCode::Hidden);
}

#[test]
fn a33_callback_receives_the_list_third() {
    assert_refused(
        "const h = (c: Channel, i: number, all: string[]) => all[0].join(); const r = channels.map(h);",
        ErrorCode::Arg,
    );
}

#[test]
fn a34_constructor_and_computed_keys() {
    assert_refused("const c = tasks['constructor'];", ErrorCode::Banned);
    assert_refused(
        "const name = 'length'; const n = tasks[name];",
        ErrorCode::Key,
    );
}

#[test]
fn a39_thrown_sdk_object() {
    let src = program("try { throw channel; } catch (e) { await e.join(); }");
    let found = codes(&src);
    assert!(found.contains(&ErrorCode::NotData), "{found:?}");
    assert!(found.contains(&ErrorCode::Unknown), "{found:?}");
}

#[test]
fn a46_forward_or_recursive_helper_returning_a_task() {
    let forward = program_with(
        "async function first(m: Macro) { const t = await later(m); return t; }\nasync function later(m: Macro) { return m.tasks.byId('x'); }",
        "",
    );
    assert!(
        codes(&forward).contains(&ErrorCode::ReturnType),
        "{:?}",
        codes(&forward)
    );

    let recursive = program_with(
        "function load(m: Macro, n: number) { const previous = load(m, n - 1); return m.tasks.byId('x'); }",
        "",
    );
    assert!(
        codes(&recursive).contains(&ErrorCode::ReturnType),
        "{:?}",
        codes(&recursive)
    );
}

#[test]
fn a38_stream_next() {
    assert_refused(
        "const it = macro.tasks.search('x'); const first = await it.next();",
        ErrorCode::NoMember,
    );
}

// Escaping the subset

#[test]
fn a08_constructor_chain() {
    assert_refused(
        "[].constructor.constructor('return globalThis')();",
        ErrorCode::Banned,
    );
}

#[test]
fn a09_computed_constructor_key() {
    assert_refused(
        "const k = 'constructor'; ({})[k][k]('return process')();",
        ErrorCode::Key,
    );
}

#[test]
fn a10_unavailable_globals() {
    for name in [
        "globalThis",
        "eval('1')",
        "Function('x')",
        "Deno",
        "fetch('x')",
        "Reflect",
        "Symbol",
        "setTimeout('code')",
    ] {
        assert_refused(&format!("const x = {name};"), ErrorCode::Name);
    }
    assert_refused("const m = await import('x');", ErrorCode::Import);
}

#[test]
fn a11_second_client() {
    let src = "import { Macro } from '@macro-inc/sdk';\nexport async function main({ macro }: CodeContext) { return { data: null }; }\n";
    assert!(codes(src).contains(&ErrorCode::Import));
    assert_refused("const m = new Macro({ token: 'x' });", ErrorCode::New);
}

#[test]
fn a12_token_in_context() {
    let src =
        "export async function main({ macro, token }: CodeContext) { return { data: null }; }\n";
    assert!(codes(src).contains(&ErrorCode::Context));
    let src = "export async function main(ctx: CodeContext) { return { data: ctx.token }; }\n";
    assert!(codes(src).contains(&ErrorCode::Context));
}

#[test]
fn a20_prototype_writes() {
    assert_refused("Array.prototype.map = 1;", ErrorCode::Banned);
    assert_refused("[].__proto__.push = 1;", ErrorCode::Banned);
    let found = codes(&program("Object.defineProperty(ids, 'x', { value: 1 });"));
    assert!(!found.is_empty(), "Object.defineProperty is not an S2 form");
}

#[test]
fn a21_builtin_names_rebound() {
    for declaration in [
        "const Promise = 1;",
        "function String() { return 1; }",
        "const JSON = 1;",
    ] {
        let found = codes(&program(declaration));
        assert!(
            found.contains(&ErrorCode::Rebind),
            "{declaration}: {found:?}"
        );
    }
}

#[test]
fn a18_methods_accessors_and_function_fields() {
    assert_refused("const o = { get x() { return 1; } };", ErrorCode::Method);
    assert_refused("const o = { toJSON() { return 1; } };", ErrorCode::Method);
    assert_refused("const o = { toString: () => 'x' };", ErrorCode::Fn);
}

#[test]
fn a35_built_in_method_taken_from_data() {
    assert_refused("const f = 'abc'.replace; f('a', 'b');", ErrorCode::Callee);
    assert_refused("const o = { at: 'abc'.at };", ErrorCode::Raw);
}

#[test]
fn a36_data_field_named_like_a_method() {
    accepted(&program("const o = { map: 5 }; o.map((x) => x);"));
}

#[test]
fn a37_data_under_any_key() {
    accepted(&program(
        "const v = 1; const a = Object.fromEntries([['then', v]]); const b = JSON.parse('{\"__proto__\": {\"x\": 1}}'); const o = {}; const k = 'then'; o[k] = v;",
    ));
}

#[test]
fn a42_constructors_classes_this() {
    assert_refused("const f = new Function('x');", ErrorCode::New);
    assert_refused("const p = new Proxy({}, {});", ErrorCode::New);
    assert_refused("const t = new task.constructor();", ErrorCode::New);
    assert_refused("class X {}", ErrorCode::Class);
    assert_refused("const self = this;", ErrorCode::This);
}

#[test]
fn a50_enumerating_an_sdk_object() {
    assert_refused("for (const k in macro) { }", ErrorCode::ForIn);
    assert_refused("const k = Object.keys(task);", ErrorCode::NotData);
}

#[test]
fn a41_second_root_and_callbacks_into_the_sdk() {
    assert_refused(
        "const [user] = await macro.users.search('x'); await macro.requestedAs(user).tasks.create({ name: 'x' });",
        ErrorCode::Hidden,
    );
    assert_refused(
        "const handler = (e: string) => e; macro.events.listen(handler);",
        ErrorCode::Hidden,
    );
}

#[test]
fn a40_reading_a_caught_error() {
    assert_refused(
        "try { await task.delete(); } catch (e) { const r = await e.response.json(); }",
        ErrorCode::Unknown,
    );
}

// Parser disagreement

#[test]
fn a22_invisible_and_look_alike_characters() {
    let escaped = program("const t = m\\u0061cro.tasks;");
    assert!(
        codes(&escaped).contains(&ErrorCode::Char),
        "{:?}",
        codes(&escaped)
    );
    let cyrillic = program("const t = m\u{0430}cro.tasks;");
    assert!(codes(&cyrillic).contains(&ErrorCode::Char));
    let zero_width = program("const t =\u{200b} macro.tasks;");
    assert!(codes(&zero_width).contains(&ErrorCode::Char));
}

#[test]
fn a23_line_separator_ends_a_comment() {
    let src = program("// note\u{2028}await macro.tasks.byId(id).delete();");
    assert!(methods(&src).contains("Task.delete"));
}

#[test]
fn a24_no_automatic_semicolons() {
    // `const a = ids` newline `(…);` is one statement in JavaScript too: a
    // call of `ids`, which is data and not callable. The key is still seen.
    let src = program("const a = ids\n(macro.tasks.create({ name: 'x' }));");
    let module = parse(&src).unwrap();
    let outcome = analyze_module(&module, &src, &table());
    let found: Vec<ErrorCode> = outcome.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(found, vec![ErrorCode::Callee]);
    assert!(outcome.analysis.methods.contains("tasks.create"));

    // A statement that really ends without `;` is E-SEMI.
    assert_refused("const a = 1\nconst b = 2;", ErrorCode::Semi);
    assert_refused("return\n{ data: 1 };", ErrorCode::Semi);
}

#[test]
fn a25_angle_brackets() {
    let found = codes(&program(
        "const a = 1; const b = 2; const c = 3; const d = 4; const r = [a < b, c > (d)];",
    ));
    assert!(found.contains(&ErrorCode::Angle), "{found:?}");
}

// The module boundary and credentials

#[test]
fn a13_sdk_objects_sent_to_the_module() {
    assert_refused("await module.leak(macro);", ErrorCode::ModuleArg);
    assert_refused("await module.leak({ task });", ErrorCode::ModuleArg);
    assert_refused("await module.leak([session]);", ErrorCode::ModuleArg);
}

#[test]
fn a14_function_sent_to_the_module() {
    assert_refused(
        "await module.run(() => macro.tasks.create({ name: 'x' }));",
        ErrorCode::Fn,
    );
}

#[test]
fn a15_sdk_objects_turned_into_text() {
    assert_refused("const s = JSON.stringify(task);", ErrorCode::NotData);
    assert_refused("const s = `${task}`;", ErrorCode::NotData);
    assert_refused("const s = String(macro);", ErrorCode::NotData);
    assert_refused("console.log(execution);", ErrorCode::NotData);
}

#[test]
fn a16_sdk_objects_copied() {
    assert_refused("const copy = { ...task };", ErrorCode::Spread);
    assert_refused("const e = Object.entries(macro);", ErrorCode::NotData);
    assert_refused("const c = Object.assign({}, task);", ErrorCode::NotData);
    assert_refused("const { ...rest } = task;", ErrorCode::Spread);
}

#[test]
fn a47_module_results_are_data() {
    let src = program("const r = await module.load({ id }); const t = r.then; const c = r.toJSON;");
    let found = codes(&src);
    // `toJSON` is a built-in method name: reading it bare is `Raw`, kept in a const.
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a48_no_token_in_scope() {
    assert_refused("const t = token;", ErrorCode::Name);
}

// Review 1 findings: each was accepted with a key missing, or broke a rule.

#[test]
fn r1_m1_list_includes_takes_exactly_one_argument() {
    let src = "export async function main({ macro }: CodeContext) {\n  const ts = [macro.tasks.byId(\"a\")];\n  ts.includes(...[await macro.tasks.byId(\"b\").delete()]);\n  return { data: null };\n}\n";
    let module = parse(src).unwrap();
    let outcome = analyze_module(&module, src, &table());
    let found: Vec<ErrorCode> = outcome.diagnostics.iter().map(|d| d.code).collect();
    assert!(found.contains(&ErrorCode::Arg), "{found:?}");
    // The spread was still analyzed, so its call is collected.
    assert!(outcome.analysis.methods.contains("Task.delete"));

    assert_refused(
        "const xs = [1]; const i = tasks.indexOf(task, task);",
        ErrorCode::Arg,
    );
    assert_refused("const has = tasks.includes(task, 1);", ErrorCode::Arg);
    assert_refused("const has = tasks.includes(...tasks);", ErrorCode::Arg);
    assert_refused("const at = tasks.lastIndexOf();", ErrorCode::Arg);
    accepted(&program(
        "const has = tasks.includes(task); const at = tasks.indexOf(task);",
    ));
}

#[test]
fn r1_m2_a_stored_empty_array_is_never_a_list_view() {
    let tuple = program(
        "const pair = [[], task];\n  const q: Task[] = pair[0];\n  q.push(task);\n  await pair[0][0].delete();",
    );
    assert!(!codes(&tuple).is_empty(), "tuple position");

    let parameter = program_with(
        "function take(p = []) { return null; }",
        "const xs = [];\n  take(xs);\n  const q: Task[] = xs;\n  q.push(task);\n  await xs[0].delete();",
    );
    assert!(!codes(&parameter).is_empty(), "parameter default");

    let callback = program(
        "ids.forEach((a, b, c, d = []) => { const q: Task[] = d; q.push(task); d[0].delete(); });",
    );
    assert!(!codes(&callback).is_empty(), "callback default");

    let promise = program(
        "const p = Promise.resolve([]);\n  const a = await p;\n  const b = await p;\n  a.push(task);\n  b.push('x');",
    );
    assert!(!codes(&promise).is_empty(), "awaited twice");

    // A fresh literal still starts any list.
    accepted(&program(
        "const q: Task[] = []; q.push(task); const r = flag ? tasks : [];",
    ));
}

#[test]
fn r1_m3_banned_names_in_parentheses() {
    assert_refused(
        "const proto = ({})[(\"__proto__\")];\n  proto.method = 'DELETE';",
        ErrorCode::Banned,
    );
    assert_refused("[][(\"__proto__\")].push = 1;", ErrorCode::Banned);
    assert_refused("const c = ids[(\"constructor\")];", ErrorCode::Banned);
    assert_refused("const o = {}; o[((\"__proto__\"))] = 1;", ErrorCode::Banned);
    assert_refused("const o = { [(\"__proto__\")]: 1 };", ErrorCode::Banned);
}

#[test]
fn r1_m4_list_sort_needs_a_comparator() {
    assert_refused("const s = tasks.toSorted();", ErrorCode::Arg);
    assert_refused("tasks.sort();", ErrorCode::Arg);
    accepted(&program(
        "const s = ids.sort(); const t = tasks.toSorted((a, b) => 0);",
    ));
}

#[test]
fn r1_nits() {
    // N1: an array-pattern rest of a handle.
    assert_refused("const [...rest] = task;", ErrorCode::Spread);
    // N2: a spread initial value.
    assert_refused(
        "const n = tasks.reduce((total, t) => total, ...ids);",
        ErrorCode::Arg,
    );
    // N5: a caught value may be a falsy primitive that `&&` lets through.
    assert_refused(
        "try { await task.delete(); } catch (e) { const v = e && task; }",
        ErrorCode::Mixed,
    );
    accepted(&program(
        "const v = task && task.id; const w = tasks && tasks.length;",
    ));
    // N6: the program never calls main.
    let calls_main = program_with("async function again() { return main({}); }", "");
    assert!(
        codes(&calls_main).contains(&ErrorCode::Context),
        "{:?}",
        codes(&calls_main)
    );
}
