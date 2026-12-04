# universal_input

## What it is

Read-only intent classification and editable field extraction for Command K,
and the due date read from an email thread for Focus. Suggestions carry display
text, never authorized entity ids; submission and permission checks belong to
the destination services.

## Start here

- `src/domain.rs`: admission, draft bounds, verbatim notes, event timestamps.
  `src/domain/temporal/` resolves typed temporal expressions against the request
  clock; `src/domain/fallback.rs` is provider failover; `src/domain/search.rs`
  picks the search type before extracting its facets.
- `prompts/`: classification questions and extraction instructions; file map in
  `prompts/README.md`.
- `src/outbound.rs` (model router), `src/outbound/clairic.rs` (typed content
  extraction), `src/outbound/temporal.rs` (temporal facts).
- `src/domain/temporal/thread_due_date.rs` + `src/outbound/thread_due_date.rs`:
  a thread's due date and meeting day for `email_focus_worker`.
- `src/inbound/axum_router.rs`: HTTP routes, mounted under `/universal_input`
  by the harness.

## Recipes

- New suggestion field: add it to `InputIntent::extraction_fields` with typed
  guidance, or to the temporal path; the response-field ownership test catches
  omissions. Task creation properties come from the dynamic catalog.
- New search facet: shared web search schema → typed Rust response and field
  guidance → regenerate clients → keep
  `apps/web/src/features/universal-input/queries/extracted-search.ts` exhaustive
  → add a baseline example.

## Checks

- `cargo test -p universal_input` (`SQLX_OFFLINE` unset) and `just check`.
- With model credentials, the opt-in prompt regressions:
  `cargo test -p universal_input search_query_excludes_consumed_filters -- --ignored`,
  `cargo test -p universal_input document_search_reads_its_author -- --ignored`,
  `cargo test -p universal_input message_search_reads_who_posted_said_or_messaged -- --ignored`,
  `cargo test -p universal_input search_type_reads_documents_written_by_a_person -- --ignored`.
- `python3 -m unittest discover -s crates/universal_input/eval -p 'test_*.py'`
  (baseline comparison logic, no providers).
- With model credentials: `cargo run -p universal_input --example thread_due_date_eval`;
  live classification evals in `eval/README.md`.

## Gotchas

- Providers interpret natural language; domain validation never re-parses it
  with regexes.
- Every search response model field needs extraction guidance (tests enforce it).
  Person fields return first-person words as written (me, my, I); the web reads
  them as the viewer.
- Keep classification prompts within the shared Jev question limit (the intent
  prompt contract test checks). An opening destination action outweighs the
  body topic for every intent.
- Search type selection gets no task catalog; only Task field extraction does,
  so unrelated metadata can't sway another type.
- The fallback model follows answered examples: worked document searches
  (`prompts/search_document_examples.txt`) reach it as earlier turns, and their
  names stay out of `DOCUMENT_SEARCH_CASES` (a test enforces it).
- Thread due dates: anything uncertain resolves to no date, since a wrong date
  costs more than a missing one. A citation the thread lacks makes the answer
  `rejected` (200, no days).
- `/universal_input/thread-due-date` is internal-only, metered as
  `AiFeature::EmailFocus`, with no OpenAPI entry; never open it to user
  credentials or it becomes a free model proxy. Mail stays in the user message
  as untrusted data.
- Never put draft text, extracted values, provider bodies or caller labels on
  spans. Failure categories are bounded (`src/telemetry.rs`); tests read span
  fields through `src/test_spans.rs`.
- The crate denies missing documentation on public API.

## Related

- [eval/README.md](eval/README.md) · [prompts/README.md](prompts/README.md)
- Rules: `.agents/rules/observability.md`
