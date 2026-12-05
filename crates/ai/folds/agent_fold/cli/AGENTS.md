# agent_fold_cli

Command-line entry points that compose the agent fold family layers. Family guide: [`agent_fold`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `cargo check -p agent_fold_cli --all-targets`
