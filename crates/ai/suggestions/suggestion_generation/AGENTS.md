# suggestion_generation

Generations for Suggestions and routine suggestions: hidden agent sessions run
at onboarding, in each person's night (a five-minute tick over paid people seen
in the last week, 2-5 am in their zone, `core/src/night.rs`) and on request
(hourly at most), writing through the tools of `crates/ai/suggestions/suggestions` and
`crates/ai/routines/scheduled_action`. A generation is one `suggestion_generation` row plus
a suggestions session and a routines session, each only when its flag is on.
Hosted by the harness's scheduling runtime. See
[suggestions](../suggestions/AGENTS.md) and the [routine suggestions
runbook](../../../../docs/runbooks/routine-suggestions.md). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p suggestion_generation_core -p suggestion_generation_inbound -p suggestion_generation_outbound` (live DB, `SQLX_OFFLINE` unset).
- `bench/` scores real generations for synthetic personas on a local stack
  ([bench/README.md](bench/README.md)): run the section a change touches before
  and after changing a brief, prompt or session tool. `bun test
  crates/ai/suggestions/suggestion_generation/bench` after changing the bench itself.

## Gotchas

- Code here only schedules, waits, cleans up and logs; sessions do all judging
  through the tools. Add no ranking, reconciliation or retiring here.
- A state named in SQL must match its domain table (partial-index scans spell
  literals; PK writes bind `sources()`); the DB test catches drift.
- `suggestion_generation_session.closed_at` is written, never read: the
  previous release reads a NULL as open, so every move out of `open` sets it.
  Once no deployed code reads it, stop writing it, then drop it and its index.
- A running generation heartbeats; the sweep marks silent ones `interrupted`,
  ends their sessions and retries failed deletes.
- Generation sessions get a narrow code-mode scope
  (`agent_correlation::scope::SessionScope::Generation`) until deleted
  (abandoned ones keep it); a new session tool route must join its allow list.
- A routines session carrying the found work list runs with
  `withhold_content`: its turns record no content in traces.
- Only onboarding retries a routines session that suggested nothing.
- Nightly ticks read only who is due, longest waiting first; capacity is
  `MAX_NIGHTLY_RUNS` per process (`suggestion.nightly_short` counts misses).
- `routine_suggestions.generated`/`.surface` logs feed a Datadog dashboard.
- `POST /scheduled-action/scheduled-actions/suggestions/generate` is a retired
  route kept for old bundles; remove it once none call it.
