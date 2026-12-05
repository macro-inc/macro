//! Two renderings of one generated program (compact and random layout, with
//! comments and line breaks) parse to the same tree, the tree printer is
//! deterministic, and they get the same analysis. `parse` and `analyze` agree
//! on the grammar: when `parse` refuses, `analyze` refuses with exactly its
//! diagnostics; when `parse` accepts, `analyze` equals `analyze_module` on
//! that tree and refuses only with analyzer codes.
#![no_main]

use agent_language::analyze::ANALYZER_CODES;
use agent_language::generate::{self, Config, Layout, Vocabulary};
use agent_language::{
    Analysis, Diagnostic, ErrorCode, KindTable, analyze, analyze_module, parse, ts_tree,
};
use agent_language_fuzz::{check_diagnostics, fixture_table, on_small_stack, rendered};
use arbitrary::Unstructured;

/// Parse and analyze must agree on `src`; returns the analysis.
fn agree(src: &str, table: &KindTable) -> Result<Analysis, Vec<Diagnostic>> {
    let parsed = parse(src);
    let analyzed = analyze(src, table);
    match &parsed {
        Err(diagnostics) => {
            check_diagnostics(src, diagnostics, "parse");
            if analyzed.as_ref().err() != Some(diagnostics) {
                panic!(
                    "parse refused but analyze gave something else:\n{src}\nparse: {diagnostics:#?}\nanalyze: {analyzed:#?}"
                );
            }
        }
        Ok(module) => {
            let direct = analyze_module(module, src, table).into_result();
            if direct != analyzed {
                panic!(
                    "analyze differs from parse + analyze_module:\n{src}\n{analyzed:#?}\n{direct:#?}"
                );
            }
            if let Err(diagnostics) = &analyzed {
                check_diagnostics(src, diagnostics, "analyze");
                if let Some(diagnostic) = diagnostics
                    .iter()
                    .find(|d| !ANALYZER_CODES.contains(&d.code))
                {
                    panic!(
                        "parse accepted but analyze refused with a grammar code {}:\n{src}\n{}",
                        diagnostic.code.as_str(),
                        rendered(src, diagnostics)
                    );
                }
            }
        }
    }
    analyzed
}

/// The parts of an analysis that do not depend on layout.
fn summary(result: &Result<Analysis, Vec<Diagnostic>>) -> Result<Analysis, Vec<ErrorCode>> {
    match result {
        Ok(analysis) => {
            let mut analysis = analysis.clone();
            for site in &mut analysis.calls {
                site.line = 0;
                site.col = 0;
            }
            Ok(analysis)
        }
        Err(diagnostics) => Err(diagnostics.iter().map(|d| d.code).collect()),
    }
}

fn tree(src: &str) -> String {
    match parse(src) {
        Ok(module) => {
            let first = ts_tree::print_module(&module);
            let again = ts_tree::print_module(&module);
            if first != again {
                panic!("ts_tree is not deterministic:\n{src}\n{first}\n{again}");
            }
            first
        }
        Err(diagnostics) => panic!(
            "a generated program was refused:\n----\n{src}\n----\n{}",
            rendered(src, &diagnostics)
        ),
    }
}

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let mut u = Unstructured::new(bytes);

    let generated;
    let table: &KindTable = if u.arbitrary::<bool>().unwrap_or(false) {
        let json = generate::table(&mut u);
        generated = match KindTable::from_json(&json) {
            Ok(table) => table,
            Err(error) => panic!("a generated table was refused: {error}\n{json}"),
        };
        &generated
    } else {
        fixture_table()
    };

    let config = Config {
        vocabulary: Vocabulary::from_table(table),
        ..Config::default()
    };
    let program = generate::program(&mut u, &config);
    let compact = program.render(Layout::Compact);
    let random = program.render_random(&mut u);
    let (mutated, _) = generate::mutate(&program, &mut u);

    on_small_stack(|| {
        let compact_tree = tree(&compact);
        let random_tree = tree(&random);
        if compact_tree != random_tree {
            panic!(
                "two renderings parse to different trees:\n----\n{compact}\n----\n{random}\n----\n{compact_tree}\n{random_tree}"
            );
        }

        let compact_analysis = summary(&agree(&compact, table));
        let random_analysis = summary(&agree(&random, table));
        if compact_analysis != random_analysis {
            panic!(
                "two renderings get different analyses:\n----\n{compact}\n----\n{random}\n----\n{compact_analysis:#?}\n{random_analysis:#?}"
            );
        }

        let _ = agree(&mutated, table);
    });
});
