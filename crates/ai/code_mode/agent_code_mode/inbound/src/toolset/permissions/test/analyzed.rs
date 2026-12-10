//! Every whole program the permissions turn's guides carry is one the
//! analyzer accepts against the SDK kind table, as a real `sdk` would be,
//! and one that sends a module calls it.

use super::language::doc_programs;

#[test]
fn every_language_example_is_analyzed() {
    let table = agent_language::KindTable::from_json(code_mode_assets::KINDS).unwrap();
    let programs = doc_programs();
    assert!(programs.len() >= 15);
    for program in programs {
        match agent_language::analyze(&program.sdk, &table) {
            Ok(analysis) => {
                assert!(
                    !analysis.methods.is_empty(),
                    "{}: calls no SDK method:\n{}",
                    program.topic,
                    program.sdk
                );
                assert_eq!(
                    program.module.is_some(),
                    !analysis.module_functions.is_empty(),
                    "{}: module and its calls disagree:\n{}",
                    program.topic,
                    program.sdk
                );
            }
            Err(diagnostics) => panic!(
                "{}: refused:\n{}\n{}",
                program.topic,
                program.sdk,
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(&program.sdk))
                    .collect::<String>()
            ),
        }
    }
}

/// The SDK guidance a permissions turn's prompt inlines, read
/// [`super::super::in_language`], holds only programs the analyzer accepts.
/// Needs `RoutineOptions` (the compose-routines example's annotation) to be
/// a table type whose entity fields hold handles (K-ANNOT).
#[test]
fn every_inlined_guidance_program_is_analyzed() {
    use agent_code_mode_core::{GuideHost, inline_guides};
    let table = agent_language::KindTable::from_json(code_mode_assets::KINDS).unwrap();
    let text = super::super::in_language(inline_guides(GuideHost::Code));
    let mut programs = 0;
    for block in text.split("```typescript\n").skip(1) {
        let source = block.split("```").next().unwrap();
        if !source.contains("export async function main") {
            continue;
        }
        programs += 1;
        if let Err(diagnostics) = agent_language::analyze(source, &table) {
            panic!(
                "refused:\n{source}\n{}",
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(source))
                    .collect::<String>()
            );
        }
    }
    assert!(programs >= 4);
}

/// The compose-routines skill's example imports a type from the SDK, which
/// the language refuses (E-IMPORT); the permissions turn's copy drops the
/// line and keeps the program.
#[test]
fn inlined_guidance_drops_sdk_type_imports() {
    use agent_code_mode_core::{GuideHost, inline_guides};
    let original = inline_guides(GuideHost::Code);
    assert!(original.contains("import type { RoutineOptions } from '@macro-inc/sdk';"));
    let rewritten = super::super::in_language(original);
    assert!(!rewritten.contains("from '@macro-inc/sdk'"));
    assert!(rewritten.contains("const routine: RoutineOptions = {"));
}
