//! A generated program (sometimes mutated) against the fixture table or a
//! generated one: `analyze` never panics, gives the same result twice, keeps
//! every diagnostic inside the input, and an accepted program's every call
//! site reports a key listed in `methods` (request) or `free`.
#![no_main]

use agent_language::generate::{self, Config, Layout, Vocabulary};
use agent_language::{KindTable, SiteKind, analyze, parse};
use agent_language_fuzz::{check_diagnostics, fixture_table, on_small_stack, rendered, timed};
use arbitrary::Unstructured;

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
    let (src, mutated) = match u.arbitrary::<u8>().unwrap_or(0) % 4 {
        0 => (generate::mutate(&program, &mut u).0, true),
        1 => (program.render(Layout::Compact), false),
        2 => (program.render(Layout::Pretty), false),
        _ => (program.render_random(&mut u), false),
    };

    on_small_stack(|| {
        let first = timed("analyze", &src, || analyze(&src, table));
        let second = analyze(&src, table);
        if first != second {
            panic!("analyze is not deterministic:\n{src}\n{first:#?}\n{second:#?}");
        }

        match &first {
            Ok(analysis) => {
                for site in &analysis.calls {
                    let listed = match site.kind {
                        SiteKind::Request => analysis.methods.contains(&site.key),
                        SiteKind::Free => analysis.free.contains(&site.key),
                    };
                    if !listed {
                        panic!("call site {site:?} is not in the report:\n{src}\n{analysis:#?}");
                    }
                }
            }
            Err(diagnostics) => {
                check_diagnostics(&src, diagnostics, "analyze");
                if diagnostics.len() > 20 {
                    panic!("{} diagnostics (at most 20):\n{src}", diagnostics.len());
                }
                if !mutated && let Err(parsed) = parse(&src) {
                    panic!(
                        "a generated program was refused by the parser:\n----\n{src}\n----\n{}",
                        rendered(&src, &parsed)
                    );
                }
            }
        }
    });
});
