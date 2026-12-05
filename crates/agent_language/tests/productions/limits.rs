//! No input overflows the stack or takes more than linear time: nesting
//! past the limit is E-DEPTH, on a thread with the 2 MB stack every Rust
//! thread gets by default.

use agent_language::MAX_DEPTH;

use super::{codes, program, reject_bodies};

/// Runs `check` on a thread with a 2 MB stack.
fn on_small_stack(check: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(check)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn deep_nesting_is_refused_not_overflowed() {
    assert_eq!(MAX_DEPTH, 256);
    on_small_stack(|| {
        let deep = 100_000;
        let cases = [
            format!("n = {}1{};", "(".repeat(deep), ")".repeat(deep)),
            format!("n = {}1;", "!".repeat(deep)),
            format!("n = {}1{}[0];", "[".repeat(deep), "]".repeat(deep)),
            format!("{}{}", "{".repeat(deep), "}".repeat(deep)),
            format!("n = 1{};", " + 1".repeat(deep)),
            format!("n = 2{};", " ** 2".repeat(deep)),
            format!("n = xs{};", ".length".repeat(deep)),
            format!("let t: {}T{};", "Array<".repeat(deep), ">".repeat(deep)),
            format!("if (a) {};", "if (a) ".repeat(deep)),
            format!("n = {}c;", "a ? b : ".repeat(deep)),
            format!("n = {}1{};", "`${".repeat(deep), "}`".repeat(deep)),
            format!("const o = {}1{};", "{k:".repeat(deep), "}".repeat(deep)),
            format!("const {}x{} = 1;", "[".repeat(deep), "]".repeat(deep)),
            format!(
                "const f = {}1{};",
                "(x) => (".repeat(deep),
                ")".repeat(deep)
            ),
            format!("let t: {}T{};", "(".repeat(deep), ")".repeat(deep)),
            format!(
                "n = {}1{};",
                "({ ...xs.length, k: ".repeat(deep),
                " })".repeat(deep)
            ),
        ];
        for case in &cases {
            assert_eq!(codes(&program(case)), ["E-DEPTH"], "{}", &case[..40]);
        }
    });
}

#[test]
fn nesting_just_inside_the_limit_is_accepted() {
    on_small_stack(|| {
        let src = program(&format!("n = {}1{};", "(".repeat(60), ")".repeat(60)));
        assert_eq!(codes(&src), Vec::<&str>::new());
        let tree = agent_language::ts_tree::print_module(&agent_language::parse(&src).unwrap());
        assert!(tree.contains("ParenthesizedExpression"));
    });
}

#[test]
fn depth_diagnostic() {
    insta::assert_snapshot!(reject_bodies(&[&format!(
        "n = {}1{};",
        "[".repeat(300),
        "]".repeat(300)
    )]));
}

#[test]
fn nested_parentheses_are_read_once() {
    // Arrow-parameter detection must not re-read nested parentheses
    // exponentially: 50 levels of `(a = (` would take 2^50 steps.
    on_small_stack(|| {
        let src = program(&format!("n = {}1{};", "(a, ".repeat(50), ")".repeat(50)));
        let started = std::time::Instant::now();
        assert_eq!(codes(&src), ["E-COMMA"]);
        let src = program(&format!(
            "n = {}1{};",
            "((x) => ".repeat(40),
            ")".repeat(40)
        ));
        assert_eq!(codes(&src), Vec::<&str>::new());
        // Parentheses that fail as parameters are read once more as an
        // expression, and only once.
        let src = program(&format!(
            "n = {}1{}.k;",
            "({ ...xs.length, k: ".repeat(40),
            " }).k".repeat(40)
        ));
        assert_eq!(codes(&src), Vec::<&str>::new());
        assert!(started.elapsed().as_secs() < 5);
    });
}

#[test]
fn large_flat_programs_parse_in_linear_time() {
    let helper = "function f{i}(x: number) {\n  const ys = [x, x + 1, `t${x}`];\n  if (x > 2) { return ys.map((y) => ({ y, z: y })); }\n  return null;\n}\n";
    let mut src: String = (0..20_000)
        .map(|i| helper.replace("{i}", &i.to_string()))
        .collect();
    src.push_str("export async function main({ macro }: CodeContext) {}\n");
    let started = std::time::Instant::now();
    assert_eq!(codes(&src), Vec::<&str>::new());
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

/// The fastest of three parses of `src`, in seconds per byte.
fn seconds_per_byte(src: &str) -> f64 {
    let fastest = (0..3)
        .map(|_| {
            let started = std::time::Instant::now();
            let _ = agent_language::parse(src);
            started.elapsed().as_secs_f64()
        })
        .fold(f64::INFINITY, f64::min);
    fastest / src.len() as f64
}

/// `count` copies of `statement(depth)` in one program, about 200 kB.
fn repeated(statement: impl Fn(usize) -> String, depth: usize) -> String {
    let one = statement(depth);
    let count = 200_000 / one.len() + 1;
    let body: String = (0..count).map(|_| format!("    {one}\n")).collect();
    program(&body)
}

/// Fails when parsing `statement` nested `deep` levels costs much more per
/// byte than at depth 1.
fn assert_linear(name: &str, statement: fn(usize) -> String, deep: usize) {
    let shallow = seconds_per_byte(&repeated(statement, 1));
    let nested = seconds_per_byte(&repeated(statement, deep));
    assert!(
        nested < shallow * 8.0,
        "{name}: {nested:.2e} s/B at depth {deep} vs {shallow:.2e} s/B at depth 1"
    );
}

#[test]
fn parse_time_per_byte_does_not_grow_with_nesting() {
    // Parentheses read as arrow parameters or as an expression are decided
    // once per `(`, so deep nesting costs no more per byte than shallow.
    assert_linear(
        "assignment defaults",
        |d| format!("n = {}0{};", "(n = ".repeat(d), ")".repeat(d)),
        60,
    );
    assert_linear(
        "object spreads",
        |d| format!("n = {}0{}.k;", "({ ...xs, k: ".repeat(d), " }).k".repeat(d)),
        40,
    );
}

#[test]
fn the_depth_limit_is_exact() {
    on_small_stack(|| {
        let limit = MAX_DEPTH as usize;
        // The body's own block is one level, so MAX_DEPTH - 1 more blocks
        // reach the limit exactly.
        let blocks = |k: usize| program(&format!("{}{}", "{".repeat(k), "}".repeat(k)));
        assert_eq!(codes(&blocks(limit - 1)), Vec::<&str>::new());
        assert_eq!(codes(&blocks(limit)), ["E-DEPTH"]);
        // A member chain counts one level per link on top of the six levels
        // around it (two statements, assignment, binary, unary, member).
        let chain = |k: usize| program(&format!("n = xs{};", ".length".repeat(k)));
        assert_eq!(codes(&chain(limit - 6)), Vec::<&str>::new());
        assert_eq!(codes(&chain(limit - 5)), ["E-DEPTH"]);
    });
}
