# universal_input

Read-only intent classification and editable field extraction for Command K, and
the due date read from an email thread for Focus.

- `core/src/lib.rs` owns admission, draft bounds, verbatim note preservation,
  and event timestamp validation/defaults. `core/src/temporal` resolves typed, source-backed
  temporal expressions against the request clock and timezone. Providers interpret natural language;
  domain validation must not re-parse it with regexes. `core/src/fallback.rs` owns provider failover policy.
  `core/src/search.rs` selects search type before extracting its supported facets.
  Extraction schemas and field names derive from the typed search response models;
  every model field requires guidance, enforced by tests. Providers share the
  per-type query prompts (`core/prompts/extract_search_query_prompt.txt`, the
  unfiltered one, and the document one) so filter-only searches have no query.
  Person fields return first-person words as the draft writes them (me, my, I),
  because the Clairic extractor only returns words the draft contains; the web
  reads them as the viewer.
- `core/prompts/` holds classification questions and all extraction instructions, including typed field guidance
  and temporal task/output instructions; see `core/prompts/README.md` for the file map.
- `outbound/src/lib.rs` implements the field-extraction port through the shared
  model router; `outbound/src/clairic.rs` implements Cloudflare typed content extraction,
  rejects search field claims that reuse source occurrences, and
  `outbound/src/temporal.rs` extracts temporal facts with Nemotron.
- `inbound/src/axum_router.rs` owns authenticated HTTP routes. The harness root
  composes providers and mounts the router under `/universal_input`.
- `core/src/temporal/thread_due_date.rs` and `outbound/src/thread_due_date.rs` read a
  thread's due date, and the day of the meeting it is about (`event_on`), for
  `email_focus_worker`, which has no model credentials: the model states
  deadline, closure and event facts per message in one call; Rust resolves each
  against the day its own message was written and picks the one still standing.
  An event counts from the latest message stating one. The model says where it
  lies from that message (`EventTime`: still to come, held, or held on a day the
  wording puts earlier, as "last Friday" does), and Rust takes the next such day
  after the message, or the latest on or before it (before it, when held
  earlier), at most two weeks back, so a month and day with no year or a bare
  weekday names the day the mail means. The day stands after later mail for two
  weeks: the caller judges what that mail means, and later mail is about
  something else.
  Anything uncertain resolves to no date, since a wrong date costs more than a
  missing one, and a wrong event day takes a thread out of Focus early. A
  deadline or closure citing a message or text the thread lacks makes the
  whole answer `rejected`: no days, with its usage, and a 200, since the model
  did answer; only a model that could not answer fails the request.
  `/universal_input/thread-due-date` is internal-only and meters against the
  acting user as `AiFeature::EmailFocus`, which no allowance pays for:
  never open it to user credentials, or it becomes a free model proxy. It has no
  OpenAPI entry for the same reason. Mail is untrusted data: it stays in the user
  message, and the fixed system prompt says so. The response carries the read's
  token usage (`DueDateUsage`), captured from what it records, so the worker
  can chart Focus cost; the journal row is still the record of it.
- Suggestions contain display text, never authorized entity identifiers.
  Submission and permission checks belong to the destination services.
- `eval/baseline.json` and `eval/compare.py` compare live classification and
  extraction against fixed expectations; see `eval/README.md` for the frozen
  clock, fixture identity resolution, reports and before/after comparisons.
- Keep classification prompts within the shared Jev question limit; the intent
  prompt contract test validates them. Treat an opening destination action as a
  strong classification signal, above its body topic, across every intent.
- Give each new first-class suggestion field an extraction owner: add it to
  `InputIntent::extraction_fields` and typed guidance, or to the domain/temporal
  path. The response-field ownership test catches omitted fields. Task creation
  properties use the dynamic catalog and need no per-property schema edit.
- When adding a search facet, update the shared web search schema, its typed Rust
  search response and field guidance, then regenerate clients. The frontend
  `queries/extracted-search.ts` mapping covers each type-specific shared facet key;
  keep it exhaustive and add a baseline example. Tags/tagMode remain keyword text.
  Task-creation properties and task-search options use supplied catalogs. Search
  type selection receives no task catalog; only Task field extraction receives
  task options, so unrelated metadata cannot influence another type.
- The fallback model follows answered examples, not examples written into its
  instructions. Worked document searches in `prompts/search_document_examples.txt`
  reach it as earlier turns (`search_turns`). Their names, other than
  first-person words, stay out of the live document cases
  (`DOCUMENT_SEARCH_CASES`), which the examples test enforces.
- Keep all public API documented; the crate denies missing documentation.

## Observability

`core/src/telemetry.rs` defines bounded failure categories. Provider spans record model,
token usage, fallback path/reason and build-generated prompt/recipe fingerprints.
`extraction_failure` returns the `InputError` kind the failover records as
`input.fallback_reason`: `timeout`, `rate_limited`, `unavailable` (transport or
other HTTP failures) or `invalid_extraction` (an answer that could not be used);
the provider span's `input.failure` keeps the finer category. Tests read closed
span fields through `test_spans` (`core/src/test_spans.rs`), which installs one global
subscriber per test binary.
Never add draft text, extracted values, provider bodies or caller-supplied labels
to traces. Admission and failover remain domain policy; telemetry does not change
provider selection. The recipe fingerprint covers production Rust source as well
as prompt templates; it is a build identifier, not runtime configuration.
See `eval/README.md` for read-only local quality and latency evaluation.

## Checks

- `cargo test -p universal_input_core -p universal_input_inbound -p universal_input_outbound` from the repository root with `SQLX_OFFLINE`
  unset.
- `just check`.
- With model credentials configured, run the opt-in prompt regressions with
  `cargo test -p universal_input_core -p universal_input_inbound -p universal_input_outbound search_query_excludes_consumed_filters -- --ignored`
  `cargo test -p universal_input_core -p universal_input_inbound -p universal_input_outbound document_search_reads_its_author -- --ignored`,
  `cargo test -p universal_input_core -p universal_input_inbound -p universal_input_outbound message_search_reads_who_posted_said_or_messaged -- --ignored`
  and `cargo test -p universal_input_core -p universal_input_inbound -p universal_input_outbound search_type_reads_documents_written_by_a_person -- --ignored`
  (the last three check the composed extractor and each adapter on its own).
- `python3 -m unittest discover -s crates/ai/universal_input/eval -p 'test_*.py'`
  checks the baseline comparison logic without calling providers.
- With model credentials configured, measure the thread due date's quality with
  `cargo run -p universal_input_inbound --example thread_due_date_eval`.
