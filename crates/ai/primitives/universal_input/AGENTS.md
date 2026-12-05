# universal_input

Read-only intent classification and editable field extraction for Command K, and the due
date read from an email thread for Focus. Suggestions carry display text, never authorized
entity ids; submission and permission checks belong to the destination services. Routes:
`inbound/src/axum_router.rs`, mounted under `/universal_input` by the harness. Prompts:
[core/prompts/README.md](core/prompts/README.md); evals: [eval/README.md](eval/README.md). Layers: `core`, `inbound`, `outbound`.

## Recipes

- New suggestion field: add it to `InputIntent::extraction_fields` with typed guidance, or
  to the temporal path (`core/src/temporal/`); the response-field ownership test catches
  omissions. Task creation properties come from the dynamic catalog.
- New search facet: shared web search schema → typed Rust response and field guidance →
  regenerate clients → keep
  `apps/web/src/features/universal-input/queries/extracted-search.ts` exhaustive → add a
  baseline example.

## Checks

- `cargo test -p universal_input_core -p universal_input_inbound -p universal_input_outbound` (`SQLX_OFFLINE` unset).
- With model credentials: the ignored prompt regressions in `outbound/src/test.rs`
  (`cargo test -p universal_input_outbound -- --ignored`), `cargo run -p universal_input_inbound --example
  thread_due_date_eval`, and the live evals in `eval/README.md`.
- `python3 -m unittest discover -s crates/ai/primitives/universal_input/eval -p 'test_*.py'` (baseline
  comparison logic, no providers).

## Gotchas

- Providers interpret natural language; domain validation never re-parses it with regexes.
- Every search response field needs extraction guidance (tests enforce it). Person fields
  return first-person words as written (me, my, I); the web reads them as the viewer.
- Keep classification prompts within the shared Jev question limit (the intent prompt
  contract test checks). An opening destination action outweighs the body topic.
- Search type selection gets no task catalog; only Task field extraction does, so
  unrelated metadata can't sway another type.
- The fallback model follows answered examples: worked document searches
  (`prompts/search_document_examples.txt`) reach it as earlier turns, and their names stay
  out of `DOCUMENT_SEARCH_CASES` (a test enforces it).
- Thread due dates (`thread_due_date.rs` in `core/src/temporal/` and `outbound/src/`):
  anything uncertain resolves to no date. A citation the thread lacks makes the answer
  `rejected` (200, no days).
- `/universal_input/thread-due-date` is internal-only, metered as `AiFeature::EmailFocus`,
  with no OpenAPI entry; never open it to user credentials or it becomes a free model
  proxy. Mail stays in the user message as untrusted data.
- Never put draft text, extracted values, provider bodies or caller labels on spans.
  Failure categories are bounded (`src/telemetry.rs`); tests read span fields through
  `src/test_spans.rs`.
