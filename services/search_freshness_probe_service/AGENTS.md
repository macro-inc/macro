# search_freshness_probe

## What it is

Search freshness, end to end: once a minute per round kind, the probe writes a
random word into an entity of its own user through the public gateway, searches
for it as a client does, and records how long until search shows the change
(`search.freshness.probe_*`, the contract of
`infra/stacks/monitoring/monitors/search-freshness.ts`). No HTTP API besides
`GET /health`.

## How it works

- `src/domain/probe.rs`: one loop per rotation, one `search.freshness_probe`
  span per round; an overrun delays only its own rotation.
- `src/domain/watch.rs`: polls until every check holds in one poll; within 60 s
  is `seen`, later `late`. Failing searches end the round `search_failed`, not a
  miss.
- `src/domain/rotation.rs`: each type's cycle of creates, edits, renames and
  deletes, plus the crowded-prefix recall round (`LatePrefixWord`).
- `src/outbound/`: the gateway routes, authenticated with the user API key.

## Config

`PROBE_USER_API_KEY` (Doppler project `search-freshness-probe`, `dev` and `prd`):
the key of the environment's dedicated probe user; required, no fallback.
`ENVIRONMENT` picks the gateway; `OVERRIDE_API_GATEWAY_URL` points elsewhere.

## Recipes

- Seed a call record with a transcript, titled `Search probe`, once per probe
  user; until then call rounds report `fixture_missing`, which no monitor
  counts. The agent session fixture is created by the probe itself.
- Run against dev with a user no running probe acts as:
  `ENVIRONMENT=dev PORT=<free port> PROBE_USER_API_KEY=... cargo run -p
  search_freshness_probe`; each round logs `probe round finished`.

## Checks

- `cargo test -p search_freshness_probe` (no database; `SQLX_OFFLINE=true`).

## Gotchas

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

## Related

- Runbook: [search freshness](../../docs/runbooks/search-freshness.md)
- Stack: `infra/stacks/search-freshness-probe`
