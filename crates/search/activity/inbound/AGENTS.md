# activity_inbound

## What it is

Part of `activity` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `activity_core`.
- Used by: composition roots.

HTTP and Kafka adapters forward verified identities and materialized envelopes
to core services. The independent activity-topic listener uses both the
`consumer` and `realtime` features. Preserve agent correlation and verb context before ingest.

## Checks

- `cargo check -p activity_inbound --all-features --tests`

- `cargo test -p activity_inbound --all-features`.
