# agent_fold_cli

Command-line entry points that compose the agent fold family layers. Family guide: [`agent_fold`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the package dependencies; Cargo auto-discovers `src/bin/fold_jsonl/main.rs` as the `fold_jsonl` binary.
- `src/bin/fold_jsonl/` separates `main.rs` (composition), `inbound.rs` (clap grammar, exit codes, human and `--json` rendering), `core.rs` (pure JSONL parsing, `RecordingReader` port, and folding), and `outbound.rs` (local filesystem reader).

## Boundaries

- Keep folding domain behavior in `agent_fold_core`, pure JSONL parsing in `core.rs`, and filesystem I/O in `outbound.rs`.
- `fold_jsonl` reads only a local JSONL recording file; command output (human transcript or single-document `--json`) goes strictly to stdout and errors go strictly to stderr.

## Checks

- `just rust-test -p agent_fold_cli`
- `just clippy -p agent_fold_cli --all-targets -- -D warnings`
