//! Raw bytes into `parse`: never a panic or stack overflow, time linear in the
//! input, every diagnostic inside the input. Accepted programs also go through
//! the tree printer and the analyzer (fixture table).
#![no_main]

use agent_language::{analyze, parse, ts_tree};
use agent_language_fuzz::{check_diagnostics, fixture_table, on_small_stack, timed};

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let src = String::from_utf8_lossy(bytes);
    on_small_stack(|| {
        match timed("parse", &src, || parse(&src)) {
            Ok(module) => {
                let _ = ts_tree::print_module(&module);
                if let Err(diagnostics) = timed("analyze", &src, || analyze(&src, fixture_table())) {
                    check_diagnostics(&src, &diagnostics, "analyze");
                }
            }
            Err(diagnostics) => check_diagnostics(&src, &diagnostics, "parse"),
        }
    });
});
