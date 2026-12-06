# agent_git_cli

Command-line entry points that compose the agent git family layers. Family guide: [`agent_git`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `cargo check -p agent_git_cli --all-targets`
