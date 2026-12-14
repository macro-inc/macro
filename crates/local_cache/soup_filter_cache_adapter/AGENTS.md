# soup_filter_cache_adapter

The Soup host adapter for the client cache: owns the app's GraphQL schema and
Soup projection policy, compiles Soup filter queries to the cache's IR, and
projects and patches each entity kind. Runs natively (Tauri) and as wasm (web).
See [client crates](../../clients/AGENTS.md).

## Checks

- Schema change cost: `CACHE_SCHEMA_DB=<bench database> just rust-test --release -p
  soup-filter-cache-adapter --lib schema_change_cost_on_a_retained_cache --
  --ignored --nocapture`.

## Gotchas

- Clear on proven denial or loss/change of team scope; keep first non-denied proofs and same-team regrants, and preserve authored queue recovery metadata without per-type retirement lists.

- `src/task_dependency.rs` registers task-specific replay in both hosts; apply authored deltas to the preceding effective graph, preserve teammate links and hidden-prerequisite conservatism, and keep legacy full-set decoding. A Status replay keeps the authored value's `selectedOptions`, and closedness reads their `group` before falling back to the system Completed/Canceled ids.

- Stay wasm-compatible: no `sqlx` or native-only crates in default features;
  native-only test fixtures go under the non-wasm `dev-dependencies` target.
- Native apps run this crate from their binary while the web bundle updates
  over the air. Requests use `deny_unknown_fields`, so send a new field only
  once a result shows the engine supports it.
- A projection that reads a field lists it in its kind's `INPUTS` in
  `src/projection_inputs.rs` (`a_field_no_input_names_never_changes_*` tests).
- Get parsed operations from `parsed_document`, never `Document::parse`, and
  run passes through `write_passes` with one `WriteResponse`: re-parsing or
  re-normalizing a Soup page per pass costs more than the write.
- Take a property's owner from the response whenever an entity lists it in
  `properties` (entities outside `PARENTS` have no index doc); never run the
  index `owners` lookup for a property the response already places.
- `backfill_requirements` is keyed by operation name; change a name or rule
  only with `soup_sync_stream`'s `LANE_QUERIES`, keeping names shipped apps use.
- Mail reconciliation never infers thread deletion or new membership from
  incomplete facts, and answers a query awaiting a storage backfill as
  unsupported. Keep attachment kinds in step with
  `crates/local_cache/cache_turso/src/storage/mail_attachments.rs`.
- Shared fixtures pin Rust to the web: `src/channel_list_row.rs` must match
  `apps/web/src/lib/queries/soup/graphql/channel-list-row.ts` (corpus
  `src/channel_list_row/corpus.json`, `UPDATE_CHANNEL_LIST_ROW_CORPUS=1` on its
  vitest suite), and `fixtures/` feeds both sides' tests; change them together.
- Only a channel push's unfiltered notification edge establishes status
  membership.
