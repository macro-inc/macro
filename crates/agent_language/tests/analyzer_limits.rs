//! The analyzer on the deepest programs the parser accepts, on a thread with
//! the default 2 MB stack: no overflow, no panic. And its time stays linear.

use agent_language::{KindTable, analyze, parse};

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");

fn program(body: &str) -> String {
    format!(
        "export async function main({{ macro }}: CodeContext) {{\n  const task = macro.tasks.byId('t');\n  const ids = ['a'];\n  const flag = true;\n  {body}\n  return {{ data: null }};\n}}\n"
    )
}

/// Runs `check` on a thread with a 2 MB stack.
fn on_small_stack(check: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(check)
        .unwrap()
        .join()
        .unwrap();
}

/// Each shape at nesting depth `d`.
fn shapes(d: usize) -> Vec<String> {
    vec![
        format!("const n = {}1{};", "(".repeat(d), ")".repeat(d)),
        format!("const n = {}1{};", "[".repeat(d), "]".repeat(d)),
        format!("const o = {}1{};", "{ k: ".repeat(d), " }".repeat(d)),
        format!("const s = {}1{};", "`${".repeat(d), "}`".repeat(d)),
        format!("const n = 1{};", " + 1".repeat(d)),
        format!("const n = ids{};", ".length".repeat(d)),
        format!("const s = 'a'{};", ".trim()".repeat(d)),
        format!("const n = {}1;", "!".repeat(d)),
        format!("const n = {}task.name();", "await ".repeat(d)),
        format!("const n = {}1{};", "flag ? ".repeat(d), " : 2".repeat(d)),
        format!("{}{}", "if (flag) ".repeat(d), "{ await task.delete(); }"),
        format!("{}await task.delete();{}", "{ ".repeat(d), " }".repeat(d)),
        format!("const {}x{} = [[[1]]];", "[".repeat(d), "]".repeat(d)),
        format!("const t: {}Task{} = [];", "Array<".repeat(d), ">".repeat(d)),
        format!("const f = {}1{};", "(x) => (".repeat(d), ")".repeat(d)),
        format!(
            "const r = {}task.id{};",
            "ids.map((a) => ".repeat(d),
            ")".repeat(d)
        ),
        format!("const t = {}task{};", "[".repeat(d), "]".repeat(d)),
        format!("const t = {}task{};", "{ k: ".repeat(d), " }".repeat(d)),
    ]
}

#[test]
fn the_deepest_accepted_programs_do_not_overflow() {
    on_small_stack(|| {
        let table = KindTable::from_json(SDK_TABLE).unwrap();
        let shape_count = shapes(1).len();

        for shape in 0..shape_count {
            // The deepest version of this shape the parser accepts.
            let deepest = (1..=300)
                .rev()
                .map(|depth| program(&shapes(depth)[shape]))
                .find(|src| parse(src).is_ok());

            let Some(src) = deepest else {
                panic!("shape {shape} is never accepted");
            };
            // Accepted or refused, the analysis returns.
            let _ = analyze(&src, &table);
        }
    });
}

#[test]
fn time_is_linear_in_program_size() {
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    let statement = "{ const t = macro.tasks.byId(ids[0]); await t.rename(`${ids.length}`); const xs = [t, t]; xs.push(t); }\n";
    let small = program(&statement.repeat(500));
    let large = program(&statement.repeat(5000));

    let started = std::time::Instant::now();
    let small_result = analyze(&small, &table);
    let small_time = started.elapsed();

    let started = std::time::Instant::now();
    let large_result = analyze(&large, &table);
    let large_time = started.elapsed();

    assert!(small_result.is_ok() && large_result.is_ok());

    // Ten times the input should take about ten times as long, not a hundred.
    assert!(
        large_time < small_time * 40 + std::time::Duration::from_millis(200),
        "500 statements took {small_time:?}, 5000 took {large_time:?}"
    );
}
