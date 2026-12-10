//! Member access: K-SDKPROP, K-MEMBER, K-RAW, K-INDEX.

use agent_language::ErrorCode;

use super::{Case, accept, refuse};

pub const CASES: &[Case] = &[
    // rule: K-SDKPROP
    accept(
        "K-SDKPROP",
        "namespace_held",
        "",
        "const ns = macro.tasks; const t = await ns.create({ name: 'x' });",
        &["tasks.create"],
    ),
    accept(
        "K-SDKPROP",
        "request_making_getter",
        "async function label(definition: PropertyDefinition) { return await definition.displayName; }",
        "",
        &["PropertyDefinition.displayName"],
    ),
    refuse(
        "K-SDKPROP",
        "hidden_member",
        "",
        "const c = macro._client;",
        ErrorCode::Hidden,
    ),
    refuse(
        "K-SDKPROP",
        "method_read",
        "",
        "const f = task.rename;",
        ErrorCode::Uncalled,
    ),
    refuse(
        "K-SDKPROP",
        "no_such_member",
        "",
        "const x = task.nothing;",
        ErrorCode::NoMember,
    ),
    refuse(
        "K-SDKPROP",
        "string_index",
        "",
        "const x = macro['tasks'];",
        ErrorCode::Index,
    ),
    // rule: K-MEMBER
    accept(
        "K-MEMBER",
        "data_fields",
        "",
        "const o = { at: 1, n: 'x' }; const s = String(o.at); const len = o.n.length;",
        &[],
    ),
    accept(
        "K-MEMBER",
        "caught_value_fields",
        "",
        "try { await task.delete(); } catch (e) { const m = e.message; const s = e.status; const d = e.data; }",
        &["Task.delete"],
    ),
    refuse(
        "K-MEMBER",
        "list_has_only_length",
        "",
        "const s = tasks.size;",
        ErrorCode::NoMember,
    ),
    refuse(
        "K-MEMBER",
        "caught_value_other_field",
        "",
        "try { await task.delete(); } catch (e) { const x = e.response; }",
        ErrorCode::Unknown,
    ),
    refuse(
        "K-MEMBER",
        "member_of_a_promise",
        "",
        "const n = task.name().length;",
        ErrorCode::NoMember,
    ),
    // rule: K-RAW
    accept(
        "K-RAW",
        "turned_into_primitives",
        "",
        "const v = 'abc'.at; const s = String(v); const b = typeof ids.values === 'function'; const t = `${ids.at}`;",
        &[],
    ),
    refuse(
        "K-RAW",
        "stored_in_an_object",
        "",
        "const o = { at: 'abc'.at };",
        ErrorCode::Raw,
    ),
    refuse(
        "K-RAW",
        "passed_to_the_module",
        "",
        "await module.f('abc'.at);",
        ErrorCode::Raw,
    ),
    // rule: K-INDEX
    accept(
        "K-INDEX",
        "numeric_and_literal",
        "",
        "const t = tasks[0]; await t.rename('x'); const c = ids['length']; const p = [task, channel]; const j = 1; const either = p[j];",
        &["Task.rename"],
    ),
    refuse(
        "K-INDEX",
        "string_key",
        "",
        "const k = 'a'; const v = ids[k];",
        ErrorCode::Key,
    ),
    refuse(
        "K-INDEX",
        "index_of_a_promise",
        "",
        "const p = task.name(); const v = p[0];",
        ErrorCode::Index,
    ),
    refuse(
        "K-INDEX",
        "index_of_a_task",
        "",
        "const v = task[0];",
        ErrorCode::Index,
    ),
];
