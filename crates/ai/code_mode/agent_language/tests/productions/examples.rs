//! Every example program of section 8 of the spec is accepted.

use super::accept;

/// The spec, read at compile time.
const SPEC: &str = include_str!("../../../../../../docs/design/agent-language.md");

/// The `sdk` programs of section 8 (code blocks with `export async function main`).
fn example_programs() -> Vec<String> {
    let start = SPEC.find("## 8. Example programs").unwrap();
    let end = SPEC.find("## 9. Open questions").unwrap();
    let section = &SPEC[start..end];
    section
        .split("```typescript\n")
        .skip(1)
        .filter_map(|block| block.split("```").next())
        .filter(|block| block.contains("export async function main"))
        .map(str::to_string)
        .collect()
}

#[test]
fn section_eight_programs_are_accepted() {
    let programs = example_programs();
    assert_eq!(programs.len(), 16);
    for program in &programs {
        accept(program);
    }
}

#[test]
fn every_prefix_of_an_example_parses_without_panicking() {
    for program in example_programs() {
        for (index, _) in program.char_indices() {
            let _ = agent_language::parse(&program[..index]);
        }
    }
}
