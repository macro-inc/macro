# agent_git_cli

Command-line entry points that compose the agent git family layers. Family guide: [`agent_git`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/bin/` contains the composition roots and CLI inbound modules.
- `brain-migrations` requires `--env <dev|prod>` and the selected environment's
  internal API key file.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `cargo check -p agent_git_cli --all-targets`
