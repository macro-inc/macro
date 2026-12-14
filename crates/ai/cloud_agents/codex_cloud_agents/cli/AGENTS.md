# codex_cloud_agents_cli

Command-line entry points that compose the codex cloud agents family layers. Family guide: [`codex_cloud_agents`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `just rust-check -p codex_cloud_agents_cli --all-targets`
