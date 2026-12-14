# agent_session_cli

Command-line entry points that compose the agent session family layers. Family guide: [`agent_session`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.
- `backfill_turn_states` requires `--env dev|prod` and previews by default.
  Follow the [turn projection runbook](../README.md#agent-session-activity-projection)
  for credentials, write approval, and output. Keep its target and confirmation
  logic local to that binary.
- `seed_jsonl` is a local-only fixture seeder that inserts a fresh session from
  a JSONL recording without overwriting existing rows. It targets only loopback
  PostgreSQL hosts (`localhost`, `127.0.0.0/8`, `::1`), rejects non-loopback
  targets and ambient `PG*` overrides with exit code 3, writes results to
  stdout (human text or `--json`), and writes progress and tracing to stderr.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `just rust-check -p agent_session_cli --all-targets`
