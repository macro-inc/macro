# memory

Composed AI memory: private explicit preferences, privacy-reviewed professional
profiles, and daily activity rolled into calendar weeks, months and a long-term summary.
Legacy `memory` rows stay private and are never copied into shared profiles. `ai_tools`
composes it (`ai_tools/src/memory.rs`) and hosts the one-user CLI
(`cargo run -p agent_tools --bin memory`); this crate never depends on `ai_tools`.
Design: [composed memory](../../../../docs/architecture/composed-memory.md). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p memory_core -p memory_inbound -p memory_outbound` (`SQLX_OFFLINE` unset, migrated local database).
- Judge questions or thresholds: with `TYPESAFE_API_KEY` set,
  `cargo test -p memory_core -p memory_inbound -p memory_outbound --lib jev_judge::eval -- --ignored --nocapture`.
- Tool changes: `bun gen-tools` in `apps/web`.

## Gotchas

- The privacy judge (`outbound/jev_judge.rs`: one Jev call per piece, one yes/no
  question and threshold per `Rule`) fails closed: no `TYPESAFE_API_KEY` or a failed
  call saves no memory (`ReviewUnavailable`, 503). Explicit memory is held only to the
  sensitive-information rules.
- Explicit edits need a current revision, use one-based lines, and are never made by
  generation; deletion works even when older content would fail review.
- Reads enroll a user for daily generation but never launch it. Current memberships
  decide shared profile and activity access on every request.
- Daily reports are immutable; weeks and months rebuild from dailies (UTC weeks start
  Monday), and only the summary uses its prior version. Profile revisions guard the
  atomic component commit.
- A 25-minute database lease bounds concurrent workers; each generation times out at 20
  minutes. Days commit in order: a failed day retries with growing delay and is given
  up after `MAX_REFRESH_ATTEMPTS`, committing the pieces that passed review (kept in
  `memory_refresh_piece` between attempts).
- A day with no activity (`MemoryActivity::acted_on`, agent work included) commits
  without model calls. So does a scheduled claim for a user away longer than
  `AWAY_AFTER` (14 days), keeping only staged pieces; missed days are not caught up on
  return. `refresh`/`refresh_through` (the CLI) skip that check.
- The cron (`src/schedule.rs`, hosted by cognition outside local) retries due users
  every five minutes. The PostHog flag `disable-memory-refresh` (context
  `memory-refresh`) stops the batch before each claim; a failed flag read keeps refresh
  running.
