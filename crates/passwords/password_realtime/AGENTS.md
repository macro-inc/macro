# password_realtime

Keeps the web vault live: consumes `macro.password_vault` hints (ids only) and fans them
out to this process's GraphQL subscribers, keyed by vault. Starts no tasks itself; DSS
runs the consumer. What a hint means → `crates/graphql/graphql_passwords` (re-reads each id
through `passwords`); publishing → `crates/passwords` (`VaultChangeSink`); event types
→ `crates/passwords/password_events`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md).

## Gotchas

- Hints grant nothing and carry no names; never widen them. A subscriber that falls
  behind is closed and must re-read the vault, as after any resubscribe.
- The Kafka consumer (`kafka` feature) is ungrouped, starts at the end of every
  partition, and commits nothing.
- `run` returns after five failed receives in a row; DSS restarts it with backoff (5 s
  doubling to 5 min). Since a consumer starts at the end of the topic, `run` closes every
  open subscription when it starts and when it stops: readers resubscribe and re-read
  instead of waiting on hints nobody heard.
- Rollout: `macro.password_vault` must exist before a DSS that consumes it deploys. A
  missing topic never fails startup; it only turns live updates off until it appears.
