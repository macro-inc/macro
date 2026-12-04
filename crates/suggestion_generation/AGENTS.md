# suggestion_generation

## What it is

Generations for Suggestions and routine suggestions: runs of hidden agent
sessions (at onboarding, in each person's night, and on request) that write
through the tools of `crates/suggestions` and `crates/scheduled_action`.
Hosted by the harness's scheduling runtime.

## How it works

- Triggers (`GenerationTrigger`): `onboarding`, `nightly` (a five-minute
  tick over paid people seen in the last week, at a time inside 2-5 am in
  their zone, `src/domain/night.rs`) and `manual` (hourly at most).
- A generation is one `suggestion_generation` row plus a suggestions session
  and a routines session (`SessionLayout`), each only when its flag is on.
- A running generation heartbeats; the sweep marks silent ones
  `interrupted`, ends their sessions and retries failed deletes.

## Start here

- `src/domain/service.rs`: starting, running and sweeping generations.
- `src/domain/generation.rs`, `src/domain/session.rs`,
  `src/domain/nightly.rs`, `src/domain/cadence.rs`: the pure state tables,
  each tested over every pair.
- `src/outbound/pg_generation_repo.rs`: storage and the `GenerationSessions`/
  `GenerationStatuses` adapters; `src/domain/audience.rs` is
  `SuggestionAudience`.

## Scope

- Owns: `suggestion_generation`, `suggestion_generation_session`,
  `suggestion_audience`.
- Not here: what sessions may write → `crates/suggestions`,
  `crates/scheduled_action`; the session runtime → `agent_session` (stays
  feature-neutral).

## Checks

- `cargo test -p suggestion_generation` (live DB, `SQLX_OFFLINE` unset); DB
  tests check each SQL guard against its domain table.
- `bench/` scores real generations for synthetic personas on a local stack
  (`bench/README.md`): run the section a change touches before and after
  changing a brief, prompt or session tool.
- `bun test crates/suggestion_generation/bench` after changing the bench
  itself (personas, scoring, `sides.ts`, `judging.ts`).

## Gotchas

- Code here only schedules, waits, cleans up and logs; sessions do all judging
  through the tools. Add no ranking, reconciliation or retiring here.
- A state named in SQL must match its domain table (partial-index scans spell
  literals; PK writes bind `sources()`); the DB test catches drift.
- `suggestion_generation_session.closed_at` is written, never read: the
  previous release reads a NULL as open, so every move out of `open` sets it.
  Once no deployed code reads it, stop writing it, then drop it and its index.
- Generation sessions get a narrow code-mode scope
  (`agent_correlation::scope::SessionScope::Generation`) until deleted
  (abandoned ones keep it); a new session tool route must join its allow list.
- A routines session carrying the found work list runs with
  `withhold_content`: its turns record no content in traces.
- Only onboarding retries a routines session that suggested nothing; elsewhere
  nothing is a fine answer.
- Nightly ticks read only who is due, longest waiting first; capacity is
  `MAX_NIGHTLY_RUNS` per process (`suggestion.nightly_short` counts misses).
- `routine_suggestions.generated`/`.surface` logs feed a Datadog dashboard.
- `POST /scheduled-action/scheduled-actions/suggestions/generate` is a
  retired route kept for old bundles; remove it once none call it.

## Related

- `crates/suggestions/AGENTS.md`, `docs/runbooks/routine-suggestions.md`
