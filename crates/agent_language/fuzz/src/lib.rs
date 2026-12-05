//! Checks shared by the fuzz targets in `fuzz_targets/`.
//!
//! Every target runs the library on a thread with a 2 MB stack (the size the
//! crate promises to fit, `tests/productions/limits.rs`), times each call
//! against a budget linear in the input's length, and checks that every
//! diagnostic points inside the input.

use std::sync::OnceLock;
use std::time::Duration;

use cpu_time::ThreadTime;

use agent_language::{Diagnostic, KindTable, LineIndex, Span};

/// The stack the library must fit in.
const STACK_BYTES: usize = 2 * 1024 * 1024;

/// CPU time for any input, plus a share per byte. The parser and analyzer
/// take well under a microsecond per byte; this is many times that, so only a
/// hang or a super-linear blowup goes over. Thread CPU time, not wall time, so
/// a busy machine does not trip it.
const BASE_BUDGET: Duration = Duration::from_millis(20);
const BUDGET_PER_BYTE: Duration = Duration::from_micros(4);

/// A call over budget is timed this many times in all; it is a finding only
/// if every run is over.
const TIMING_RUNS: usize = 3;

/// The section 5.1 kind table of `tests/fixtures/tables/sdk.json`.
pub fn fixture_table() -> &'static KindTable {
    static TABLE: OnceLock<KindTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        match KindTable::from_json(include_str!("../../tests/fixtures/tables/sdk.json")) {
            Ok(table) => table,
            Err(error) => panic!("the fixture table does not load: {error}"),
        }
    })
}

/// Runs `f` on a thread with the library's promised stack size. A stack
/// overflow there aborts the process, which libFuzzer reports as a crash.
pub fn on_small_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, f);
        match handle.map(|handle| handle.join()) {
            Ok(Ok(value)) => value,
            Ok(Err(panic)) => std::panic::resume_unwind(panic),
            Err(error) => panic!("could not start the fuzz thread: {error}"),
        }
    })
}

/// The time `src` may take.
pub fn budget(src: &str) -> Duration {
    let bytes = u32::try_from(src.len()).unwrap_or(u32::MAX);
    BASE_BUDGET + BUDGET_PER_BYTE * bytes
}

/// Runs `f` (a call on `src`) and panics if it uses more CPU time than
/// `src`'s budget on every one of `TIMING_RUNS` runs.
pub fn timed<T>(what: &str, src: &str, mut f: impl FnMut() -> T) -> T {
    let limit = budget(src);
    let start = ThreadTime::now();
    let value = f();
    let mut fastest = start.elapsed();

    for _ in 1..TIMING_RUNS {
        if fastest <= limit {
            return value;
        }
        let start = ThreadTime::now();
        let _ = f();
        fastest = fastest.min(start.elapsed());
    }

    if fastest > limit {
        panic!(
            "{what} took {fastest:?} on {} bytes (budget {limit:?}):\n{src:?}",
            src.len()
        );
    }
    value
}

/// Panics unless the span lies inside `src`, on character boundaries, with the
/// line and column of its start.
pub fn check_span(src: &str, span: &Span, context: &str) {
    let inside = span.start <= span.end
        && span.end <= src.len()
        && src.is_char_boundary(span.start)
        && src.is_char_boundary(span.end);
    if !inside {
        panic!(
            "{context}: span {span:?} is not inside the {}-byte input:\n{src:?}",
            src.len()
        );
    }

    let position = LineIndex::new(src).position(span.start);
    if position != (span.line, span.col) {
        panic!("{context}: span {span:?} starts at line:col {position:?}:\n{src:?}");
    }
}

/// Checks every diagnostic's span, and that it renders.
pub fn check_diagnostics(src: &str, diagnostics: &[Diagnostic], context: &str) {
    if diagnostics.is_empty() {
        panic!("{context}: refused with no diagnostic:\n{src:?}");
    }
    for diagnostic in diagnostics {
        let context = format!(
            "{context}: {} (found: {})",
            diagnostic.code.as_str(),
            diagnostic.found
        );
        check_span(src, &diagnostic.span, &context);
        let _ = diagnostic.render(src);
    }
}

/// The diagnostics rendered for a failure message.
pub fn rendered(src: &str, diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(src))
        .collect::<Vec<_>>()
        .join("\n")
}
