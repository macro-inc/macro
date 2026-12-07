# suggestions

Each person's feed of proactive suggestions, written by hidden generation
sessions through `macro.suggestions.*` tools and served by the harness under
`/scheduled-action/suggestions` (its OpenAPI merges into the scheduler's
spec). Generation runs belong to `crates/ai/suggestions/suggestion_generation`; routine
suggestions to `crates/ai/routines/scheduled_action`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Code only validates, stores and logs. Ranking, wording, topics and when a
  suggestion stops mattering are the session's call; refused writes answer
  `{ ok: false, problems }`. Add no reconciliation, auto-retire or scoring.
- The one exception is event resolution: keep it literal. No event covers
  deleted email threads, disconnected inboxes or team membership; the feed's
  access filter and the next generation cover those.
- Only the person's open `suggestions` generation session may call the tools
  (403 otherwise); generation sessions are refused on the person's endpoints
  (`Generating`).
- Every state write follows `core/src/lifecycle.rs`, and each SQL guard
  allows exactly its sources; `pg_suggestion_repo/test/lifecycle.rs` tries
  every write from every state. Limits are checked under a per-person
  advisory lock.
- Runs move only through `core/src/run.rs` with compare-and-set under a
  `claimed_until` hold. Never start a run twice (a lost answer stays
  `starting`). Lock the suggestion row before the run row.
- A run started with no `sends` gets a `no_send` credential scope; rewriting
  `prompt` or `sends` while a run is unsettled is refused.
- A run's prompt starts with a mention chip for each item it is about whose
  kind has one (`core/src/item_mentions.rs`), as the web composer draft
  does, so the items it calls "attached" can be read.
- Routine suggestions move only with their routine card
  (`crates/ai/suggestions/suggestions_db_utils`), and every closing path tolerates a missing
  one (drafted by a replica on the previous release).
- Gate every entry point on `enable-suggestions`; event resolution isn't.
- Deleting a kind's row deletes its suggestion by trigger; reads skip and log
  rows that don't decode instead of failing the feed.
- Texts go through `crates/ai/primitives/shown_text`: name items by target, never copy them
  into words. Reply drafts attach only from the person's own inbox
  (`is_own_inbox`). Deleting a draft emits no event; the feed marks it
  `unsent` via `SuggestionDrafts::unsent_email_drafts` (omitted and logged as
  `suggestions.drafts_unread` on read failure).
- Section topic keys are `area:<area>`; the web groups by that prefix alone.

## Checks

- `cargo test -p suggestions_core -p suggestions_inbound -p suggestions_outbound` (live DB, `SQLX_OFFLINE` unset). After an API
  change, regenerate the scheduler spec and clients (`add-sdk-endpoint`).

Runbook: `docs/runbooks/routine-suggestions.md`.
