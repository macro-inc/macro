# agent_language

Parser, static rules and (from the analyzer) permission analysis for the SDK
program language. The language is defined by
[`docs/design/agent-language.md`](../../docs/design/agent-language.md):
implement it exactly; a change to the language starts there.

## Invariants

- Pure: no I/O, no environment, no threads in `src/`. `examples/check.rs` is
  the only front end that reads files or stdin.
- No panic on any input: `lib.rs` denies `unwrap`, `expect`, `panic`,
  indexing, `unreachable`, `todo` and `unimplemented` outside tests. Slice
  with `.get(..)`.
- No stack overflow: every recursive production goes through
  `Parser::enter` (nesting limit `MAX_DEPTH`, E-DEPTH), and loops that build
  left-nested trees call `check_chain`. The dev profile builds this crate
  optimized (root `Cargo.toml`) so the limit fits a 2 MB thread stack;
  `tests/productions/limits.rs` checks it on such a thread.
- Linear time: whether `(` opens arrow parameters is decided by a bracket
  scan (`parser/brackets.rs`, each byte scanned once) before anything is
  parsed, so every `(` is parsed once; never add backtracking that re-reads
  nested input. `limits.rs` times it.
- One parser method per grammar production, named after it in snake case;
  list each in `PRODUCTIONS` and mark its test with `// production: <name>`.
  Removed syntax gets a refusal with its own `ErrorCode`, never E-SYNTAX.
- `parse` = grammar (`src/parser/`) then static rules (`src/rules/`); both
  stop at the first error except missing semicolons, which are collected.
- `ts_tree` must print exactly what TypeScript's tree gives under
  `tests/differential/TREE_FORMAT.md`.

## Checks

- `cargo test -p agent_language` (snapshots: `INSTA_UPDATE=always` then
  review the `.snap` diff; the coverage test fails if a production or a
  parser error code has no test).
- `cargo clippy -p agent_language --all-targets -- -D warnings`.
- `cargo run -q -p agent_language --example check -- FILE` renders a
  program's diagnostics; `--batch` is the JSON-lines contract.
