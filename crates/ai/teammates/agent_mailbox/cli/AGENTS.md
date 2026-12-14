# agent_mailbox_cli

Command-line entry points that compose the agent mailbox family layers. Family guide: [`agent_mailbox`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `just rust-check -p agent_mailbox_cli --all-targets`
