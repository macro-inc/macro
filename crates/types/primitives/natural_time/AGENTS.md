# natural_time

Reads English date phrases ("next friday at 3", "nov 5-7", "in 2 hours") into
calendar dates without a model. The reading rules in the `src/lib.rs` docs are
the spec; every rule has cases in `src/test.rs`. The browser calls it through
`src/wasm.rs` (wasm32 only), loaded by `apps/web/src/lib/core/natural-time/`.

## Checks

- `cargo clippy -p natural_time --target wasm32-unknown-unknown`
- In `apps/web`: `just build-natural-time-wasm`, then
  `bun run test -- src/features/reminders src/lib/core/natural-time`.

## Gotchas

- Never read the clock inside the crate; `read` takes `now`, so tests stay
  fixed and the browser passes its own wall time. Time zones and instants are
  the caller's.
- Stay wasm-safe: the crate is excluded from `workspace-hack` in
  `.config/hakari.toml`; add no dependency that fails on
  `wasm32-unknown-unknown`.
- `in 2 hours` is `Moment::After` (elapsed), not a wall time, so callers add it
  to the current instant and stay right across daylight saving changes.
- Words live in `src/words.rs` tables (a name, its shortest unambiguous
  prefix, aliases); the `words` tests fail if a spelling reads as two values.
  Item parsers in `src/grammar.rs` are ordered: longer readings first in
  `element`.
- A repeat reads as its first occurrence plus a `Repeat`: `repeat` in
  `src/grammar/repeat.rs` emits `Item::Repeat`; in `src/phrase.rs`,
  `take_until` takes the ending off first, then `take_repeat` folds in the
  days written beside it; `first_occurrence` in `src/resolve.rs` places it.
  Browser callers that can't hold a repeat must reject a reading whose
  `repeat` is set.
- A change to what the browser receives also changes the types in
  `apps/web/src/lib/core/natural-time/wasm-module.ts`.
