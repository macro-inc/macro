# suggestions

## What it is

Suggestions: each person's feed of proactive suggestions (a prompt to run, a
note about specific items, or a routine suggestion), written by hidden
generation sessions through `macro.suggestions.*` tools and acted on by the
person. Served by the harness under `/scheduled-action/suggestions`; its
OpenAPI merges into the scheduler's spec.

## Start here

- `src/domain/service.rs`: the tools' rules and per-generation limits.
- `src/domain/check.rs`: validation; `src/domain/prompt.md`: the
  generation session's brief (including the self-check against cited items).
- `src/domain/lifecycle.rs`, `src/domain/run.rs`: the suggestion lifecycle
  table and the background-run state machine.
- `src/domain/resolution.rs` + `src/inbound/kafka_consumer.rs`: closing
  suggestions from events; `src/inbound/run_consumer.rs`: run lifecycle.
- `src/outbound/pg_suggestion_repo.rs`: base row plus one child table per
  kind; limits checked under a per-person advisory lock.

## Scope

- Owns: the `suggestion*` tables and `suggestion_change` log; the shared
  generation vocabulary and the `GenerationSessions`/`SuggestionAudience`
  ports.
- Not here: generation runs and sessions → `crates/suggestion_generation`;
  routine suggestions → `crates/scheduled_action`.

## Checks

- `cargo test -p suggestions` (live DB, `SQLX_OFFLINE` unset).
- After an API change: regenerate the scheduler spec and clients
  (`add-sdk-endpoint` skill); SDK methods in
  `packages/sdk/src/entities/suggestions`.

## Gotchas

- Code only validates, stores and logs. Ranking, wording, topics and when a
  suggestion stops mattering are the session's call; refused writes answer
  `{ ok: false, problems }`. Add no reconciliation, auto-retire or scoring code.
- The one exception is event resolution: keep it literal. No event covers
  deleted email threads, disconnected inboxes or team membership; the feed's
  access filter and the next generation cover those.
- Only the person's open `suggestions` generation session may call the
  `macro.suggestions.*` tools (403 otherwise), and generation sessions are
  refused on the person's endpoints (`Generating`).
- Every state write follows `src/domain/lifecycle.rs`, and each SQL guard
  allows exactly its sources;
  `src/outbound/pg_suggestion_repo/test/lifecycle.rs` tries every write from
  every state.
- Runs move only through `src/domain/run.rs` with compare-and-set under a
  `claimed_until` hold. Never start a run twice (a lost answer stays
  `starting`). Lock the suggestion row before the run row to avoid deadlocks.
- A run started with no `sends` gets a `no_send` credential scope; rewriting
  `prompt` or `sends` while a run is unsettled is refused.
- Routine suggestions move only with their routine card
  (`crates/suggestions_db_utils`), and every closing path tolerates a missing
  one (drafted by a replica on the previous release).
- Gate every entry point on `enable-suggestions`; event resolution isn't gated.
- Deleting a kind's row deletes its suggestion by trigger; reads skip and log
  rows that don't decode instead of failing the feed.
- Texts go through `crates/shown_text`: name items by target, never copy them
  into words. Reply drafts attach only from the person's own inbox
  (`is_own_inbox`); deleting a draft emits no event so its link stays for the
  next session, while the feed marks each card's draft `unsent` via
  `SuggestionDrafts::unsent_email_drafts` (omitted on read failure, logged as
  `suggestions.drafts_unread`).
- Section topic keys are `area:<area>`; the web groups by that prefix alone.

## Related

- Docs: `docs/runbooks/routine-suggestions.md` · Skill: `add-sdk-endpoint`
