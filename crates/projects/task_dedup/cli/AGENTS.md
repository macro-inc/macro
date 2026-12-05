# task_dedup_cli

Command-line entry points that compose the task dedup family layers. Family guide: [`task_dedup`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `cargo check -p task_dedup_cli --all-targets`
