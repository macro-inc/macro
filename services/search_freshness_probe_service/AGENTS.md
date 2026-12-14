# search_freshness_probe

Once a minute per round kind, writes a random word into an entity of its own
user through the public gateway, searches for it as a client does, and records
how long until search shows it (`search.freshness.probe_*`, the contract of
`infra/stacks/monitoring/monitors/search-freshness.ts`). One
`search.freshness_probe` span per round; within 60 s is `seen`, later `late`,
failing searches `search_failed`. Operations:
[runbook](../../docs/runbooks/search-freshness.md).

## Checks

- `just rust-test -p search_freshness_probe` (no database; `SQLX_OFFLINE=true`).
- Against dev, with a user no running probe acts as: `ENVIRONMENT=dev
  PORT=<free port> PROBE_USER_API_KEY=... cargo run -p search_freshness_probe`;
  each round logs `probe round finished`.

## Gotchas

- `PROBE_USER_API_KEY` is the environment's dedicated probe user's key
  (required, no fallback).
- Call rounds need a call record with a transcript titled `Search probe`, seeded
  once per probe user; until then they report `fixture_missing`, which no
  monitor counts.
- A delete round only covers the search route's database check, not the index;
  creates, edits and renames cover the whole pipeline.
- `CROWDED_PREFIX` (`src/main.rs`) must start more than 256 indexed words per
  shard of the documents index in every environment, or the round passes
  whatever search does.
- Nothing the probe makes may be shared: it turns off the team's default link
  share right after creating, deletes what it can't unshare, and never mentions
  anyone.
- Never run two probes as one user: each renames the same fixtures and counts
  the other's titles as misses (hence `minimumHealthyPercent: 0`).
- Writes remove what they replace for good: a trashed document stays indexed,
  and the project purge route ignores untrashed projects, so trash then purge.
- Shutdown deletes what the process created; a crash leaves a few
  `Search probe <token>` entities behind. A failed write resets that type.
