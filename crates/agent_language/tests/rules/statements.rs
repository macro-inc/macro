//! Statements: K-FOR, K-TRY, K-THROW, K-NOSPREAD, K-RESULT.

use agent_language::ErrorCode;

use super::{Case, accept, refuse};

pub const CASES: &[Case] = &[
    // rule: K-FOR
    accept(
        "K-FOR",
        "every_loop",
        "",
        "for (const t of tasks) { await t.rename('x'); } for (let i = 0; i < tasks.length; i++) { const t = tasks[i]; } for await (const found of macro.tasks.search('x')) { await found.delete(); } while (flag) { break; } for (const [n, t] of tasks.entries()) { const k = n + 1; }",
        &["Task.delete", "Task.rename", "tasks.search"],
    ),
    accept(
        "K-FOR",
        "for_await_over_promises",
        "",
        "for await (const n of tasks.map((t) => t.name())) { const s = n.trim(); }",
        &["Task.name"],
    ),
    refuse(
        "K-FOR",
        "stream_without_await",
        "",
        "for (const t of macro.tasks.search('x')) { }",
        ErrorCode::Iterate,
    ),
    refuse(
        "K-FOR",
        "promise_as_a_test",
        "",
        "if (task.name()) { }",
        ErrorCode::AwaitTest,
    ),
    refuse(
        "K-FOR",
        "task_iterated",
        "",
        "for (const t of task) { }",
        ErrorCode::Iterate,
    ),
    // rule: K-TRY
    accept(
        "K-TRY",
        "caught_error_read",
        "",
        "try { await task.delete(); } catch (error) { const m = error instanceof Error ? error.message : String(error); } finally { console.log('done'); }",
        &["Task.delete"],
    ),
    refuse(
        "K-TRY",
        "annotation_is_not_trusted",
        "",
        "try { await task.delete(); } catch (error: any) { await error.rename('x'); }",
        ErrorCode::Unknown,
    ),
    // rule: K-THROW
    accept(
        "K-THROW",
        "error_and_rethrow",
        "",
        "try { throw new Error('x'); } catch (e) { throw e; }",
        &[],
    ),
    refuse(
        "K-THROW",
        "task_thrown",
        "",
        "throw task;",
        ErrorCode::NotData,
    ),
    // rule: K-NOSPREAD
    accept(
        "K-NOSPREAD",
        "data_and_lists",
        "",
        "const all = [...tasks, ...[task]]; const o = { ...{ a: 1 } }; const m = Math.max(...[1, 2]);",
        &[],
    ),
    refuse(
        "K-NOSPREAD",
        "spread_of_a_task",
        "",
        "const o = { ...task };",
        ErrorCode::Spread,
    ),
    refuse(
        "K-NOSPREAD",
        "array_spread_of_a_task",
        "",
        "const xs = [...task];",
        ErrorCode::Spread,
    ),
    // rule: K-RESULT
    accept(
        "K-RESULT",
        "data_and_reviews",
        "",
        "return { data: { id: task.id }, reviews: [] };",
        &[],
    ),
    accept(
        "K-RESULT",
        "images",
        "",
        "const doc = macro.documents.byId('d'); const image = await doc.canvas().render(); return { data: 1, images: [image] };",
        &["Document.canvas.render"],
    ),
    refuse(
        "K-RESULT",
        "task_in_data",
        "",
        "return { data: task };",
        ErrorCode::Result,
    ),
    refuse(
        "K-RESULT",
        "not_an_object",
        "",
        "return task;",
        ErrorCode::Result,
    ),
    refuse(
        "K-RESULT",
        "unknown_key",
        "",
        "return { data: 1, extra: 2 };",
        ErrorCode::Result,
    ),
    refuse(
        "K-RESULT",
        "task_as_an_image",
        "",
        "return { data: 1, images: [task] };",
        ErrorCode::Result,
    ),
];
