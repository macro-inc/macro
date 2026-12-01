# database_sql_runner_inbound

## What it is

Part of `database_sql_runner` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `database_sql_runner_core`.
- Used by: the `database_sql_runner` facade and composition roots.

## Checks

- `cargo check -p database_sql_runner_inbound --all-features --tests`
