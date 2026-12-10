//! Property tests over generated programs (`src/generate`): grammar programs
//! are accepted and read the same however they are laid out, mutated programs
//! are accepted or refused inside the input, and the analyzer is total and
//! deterministic over generated programs and tables. SDK programs drawn from a
//! table satisfy the report's invariants.
//!
//! Cases per property: 256, or `PROPTEST_CASES` (e.g. 20000 for a nightly
//! run).

#[path = "support/parentheses.rs"]
mod parentheses;
#[path = "support/table_strategy.rs"]
mod table_strategy;

use agent_language::generate::{Config, Layout, Vocabulary, mutate, program, sdk_program};
use agent_language::{Diagnostic, KindTable, Lookup, analyze, parse, ts_tree};
use arbitrary::Unstructured;
use proptest::prelude::*;

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");

/// proptest's defaults: 256 cases, or `PROPTEST_CASES` from the environment.
fn config() -> ProptestConfig {
    ProptestConfig::default()
}

/// Input bytes for one generated program: small to large.
fn bytes() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..6000)
}

fn spans_inside(src: &str, diagnostics: &[Diagnostic]) -> Result<(), TestCaseError> {
    prop_assert!(!diagnostics.is_empty(), "a refusal without a diagnostic");

    for diagnostic in diagnostics {
        let span = diagnostic.span;
        prop_assert!(
            span.start <= span.end && span.end <= src.len(),
            "span {span:?} outside {} bytes: {diagnostic:?}",
            src.len()
        );
        prop_assert!(src.is_char_boundary(span.start) && src.is_char_boundary(span.end));
    }

    Ok(())
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn generated_programs_are_accepted_and_read_alike_in_every_layout(input in bytes()) {
        let mut u = Unstructured::new(&input);
        let generated = program(&mut u, &Config::default());
        let compact = generated.render(Layout::Compact);
        let pretty = generated.render(Layout::Pretty);
        let spaced = generated.render_random(&mut u);

        let tree = match parse(&compact) {
            Ok(module) => ts_tree::print_module(&module),
            Err(diagnostics) => {
                return Err(TestCaseError::fail(format!("{compact}\n{diagnostics:?}")));
            }
        };

        for src in [&pretty, &spaced] {
            match parse(src) {
                Ok(module) => prop_assert_eq!(&ts_tree::print_module(&module), &tree, "{}", src),
                Err(diagnostics) => {
                    return Err(TestCaseError::fail(format!("{src}\n{diagnostics:?}")));
                }
            }
        }
    }

    #[test]
    fn mutated_programs_are_accepted_or_refused_inside_the_input(input in bytes()) {
        let mut u = Unstructured::new(&input);
        let generated = program(&mut u, &Config::default());
        let (src, _mutation) = mutate(&generated, &mut u);

        if let Err(diagnostics) = parse(&src) {
            spans_inside(&src, &diagnostics)?;
        }
    }

    #[test]
    fn analysis_of_generated_programs_is_total_and_deterministic(
        input in bytes(),
        generated_table in table_strategy::generated_table(),
    ) {
        let table = KindTable::from_json(&generated_table.text()).unwrap();
        let config = Config {
            vocabulary: Vocabulary::from_table(&table),
            ..Config::default()
        };
        let src = program(&mut Unstructured::new(&input), &config).render(Layout::Compact);

        let first = analyze(&src, &table);
        let second = analyze(&src, &table);

        if let Err(diagnostics) = &first {
            spans_inside(&src, diagnostics)?;
        }

        prop_assert_eq!(first, second);
    }

    /// SDK programs over the fixture table are accepted, and every site's key
    /// is listed exactly once: in `methods` when its member makes a request,
    /// in `free` when it does not.
    #[test]
    fn sdk_programs_report_every_site(input in bytes()) {
        let table = KindTable::from_json(SDK_TABLE).unwrap();
        let src = sdk_program(&mut Unstructured::new(&input), &table);

        let analysis = match analyze(&src, &table) {
            Ok(analysis) => analysis,
            Err(diagnostics) => return Err(TestCaseError::fail(format!("{src}\n{diagnostics:?}"))),
        };
        prop_assert_eq!(analyze(&src, &table), Ok(analysis.clone()));
        prop_assert!(analysis.methods.is_disjoint(&analysis.free));

        for site in &analysis.calls {
            let request = match table.lookup(&site.receiver, &site.member) {
                Lookup::Call(call) => call.request,
                Lookup::Prop(prop) => prop.request,
                other => return Err(TestCaseError::fail(format!("{} is {other:?}\n{src}", site.key))),
            };
            let listed = if request { &analysis.methods } else { &analysis.free };
            prop_assert!(listed.contains(&site.key), "{} missing\n{}", site.key, src);
        }

        for key in analysis.methods.iter().chain(&analysis.free) {
            prop_assert!(analysis.calls.iter().any(|site| &site.key == key), "{key} has no site");
        }
    }

    /// The same over random tables: the analyzer may refuse (the generator
    /// tracks kinds but not every rule), never panics, and an accepted
    /// program's sites are table members.
    #[test]
    fn sdk_programs_over_generated_tables_are_analyzed_soundly(
        input in bytes(),
        generated_table in table_strategy::generated_table(),
    ) {
        let table = KindTable::from_json(&generated_table.text()).unwrap();
        let src = sdk_program(&mut Unstructured::new(&input), &table);

        match analyze(&src, &table) {
            Ok(analysis) => {
                for site in &analysis.calls {
                    let member = table.lookup(&site.receiver, &site.member);
                    prop_assert!(
                        matches!(member, Lookup::Call(_) | Lookup::Prop(_)),
                        "{} is {member:?}\n{src}",
                        site.key
                    );
                }
            }
            Err(diagnostics) => spans_inside(&src, &diagnostics)?,
        }
    }
}

/// One adversarial nest of `depth` levels: content that looks like arrow
/// parameters until its innermost point, object spreads with parenthesized
/// values, arrows that do close, and assignment-looking defaults.
fn nest(shape: usize, depth: usize) -> String {
    match shape {
        0 => format!("{}a + 1{}", "(".repeat(depth), ")".repeat(depth)),
        1 => format!("{}0{}", "({ ...a, k: (".repeat(depth), ") })".repeat(depth)),
        2 => format!("{}a{}", "((b) => ".repeat(depth), ")".repeat(depth)),
        3 => format!(
            "{}c{}",
            "[a, { k: (b) }, (".repeat(depth),
            ")]".repeat(depth)
        ),
        _ => format!("{}0{}", "(a = (".repeat(depth), "))".repeat(depth)),
    }
}

/// Parses `nest` statements totalling about `bytes` bytes; returns
/// nanoseconds per byte and whether the parse reached the end (accepted, or
/// refused by a static rule that runs after the whole tree is read).
fn nanoseconds_per_byte(shape: usize, depth: usize, bytes: usize) -> (f64, bool) {
    let nest = nest(shape, depth);
    let count = (bytes / (nest.len() + 20)).max(1);
    let statements: String = (0..count)
        .map(|index| format!("  const x{index} = [{nest}];\n"))
        .collect();
    let src = format!(
        "export async function main({{}}: CodeContext) {{\n  const a = 1, b = 2, c = 3;\n{statements}}}\n"
    );
    let started = std::time::Instant::now();
    let result = parse(&src);
    let elapsed = started.elapsed().as_secs_f64();
    let read_whole = match &result {
        Ok(_) => true,
        Err(diagnostics) => diagnostics
            .iter()
            .all(|d| d.code != agent_language::ErrorCode::Depth),
    };
    (elapsed * 1e9 / src.len() as f64, read_whole)
}

/// Time per byte does not grow with nesting depth or program size (no
/// re-reading of nested parentheses), and nesting far past the limit is
/// refused at once.
/// Time per byte stays flat as programs grow and as nests deepen (each `(`
/// is parsed once), and nesting far past the limit is refused at once.
#[test]
fn adversarial_nesting_parses_in_linear_time() {
    for shape in 0..5 {
        let mut timings = Vec::new();

        for (depth, bytes) in [(1, 100_000), (1, 400_000), (16, 100_000), (16, 400_000)] {
            let (time, whole) = nanoseconds_per_byte(shape, depth, bytes);
            assert!(
                whole,
                "shape {shape} at depth {depth} hit the nesting limit"
            );
            timings.push(time);
        }

        let fastest = timings.iter().copied().fold(f64::INFINITY, f64::min);
        let slowest = timings.iter().copied().fold(0.0, f64::max);
        assert!(
            slowest < fastest * 4.0 + 100.0,
            "shape {shape}: ns/byte at (depth 1, 100 kB), (1, 400 kB), (16, 100 kB), (16, 400 kB): {timings:?}"
        );

        let src = format!(
            "export async function main({{}}: CodeContext) {{ const a = 1, b = 2, c = 3; const x = {}; }}",
            nest(shape, 10_000)
        );
        let started = std::time::Instant::now();
        let refused = parse(&src);
        assert!(refused.is_err(), "shape {shape} at depth 10000 accepted");
        assert!(
            started.elapsed().as_secs_f64() < 2.0,
            "shape {shape}: {:?}",
            started.elapsed()
        );
    }
}

/// The bracket scan's reading of each `(` equals the tree's: generated
/// programs in every layout (at least 3000, or `PROPTEST_CASES`) and the
/// section 8 examples.
#[test]
fn the_bracket_scan_agrees_with_the_parser() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config as RunnerConfig, TestRunner};

    // At least 3000 cases; more with PROPTEST_CASES.
    let cases = ProptestConfig::default().cases.max(3000);
    let mut runner = TestRunner::new_with_rng(
        RunnerConfig::default(),
        proptest::test_runner::TestRng::deterministic_rng(
            proptest::test_runner::RngAlgorithm::ChaCha,
        ),
    );
    let strategy = bytes();
    let mut checked = 0usize;
    for _ in 0..cases {
        let input = strategy.new_tree(&mut runner).unwrap().current();
        let mut u = Unstructured::new(&input);
        let generated = program(&mut u, &Config::default());
        for src in [
            generated.render(Layout::Compact),
            generated.render(Layout::Pretty),
            generated.render_random(&mut u),
        ] {
            let module = match parse(&src) {
                Ok(module) => module,
                Err(diagnostics) => panic!("generated program refused:\n{src}\n{diagnostics:?}"),
            };
            let found = parentheses::disagreements(&src, &module);
            assert!(found.is_empty(), "{src}\n{found:#?}");
            checked += src.matches('(').count();
        }
    }

    let spec = include_str!("../../../../../docs/design/agent-language.md");
    let start = spec.find("## 8. Example programs").unwrap();
    let end = spec.find("## 9. Open questions").unwrap();
    for block in spec[start..end]
        .split("```typescript\n")
        .skip(1)
        .filter_map(|b| b.split("```").next())
    {
        if block.contains("export async function main") {
            let module = parse(block).unwrap();
            let found = parentheses::disagreements(block, &module);
            assert!(found.is_empty(), "{block}\n{found:#?}");
        }
    }
    assert!(checked > 10_000, "only {checked} parentheses checked");
}
