# search_service

## What it is

Part of Search: the OpenSearch-backed search API (per-type search plus a
unified search across types), mounted into `document_storage_service`, not run
standalone.

## Start here

- `src/api/search.rs`: the router; one handler per type under
  `src/api/search/`, `unified.rs` for cross-type search.
- `src/api/search/simple/`: the simpler per-type shape the AI tools use; keep
  it in sync with the full one by hand. Its `simple_unified.rs` merges
  sources and holds one cursor slot per source.
- `src/api/search/search_operators.rs`, `src/api/search/email_operators.rs`:
  typed operators (`type:`, `from:`, `tag:`, `in:`, Mail's operators).
- `src/domain/search_lanes.rs`, `src/domain/search_allowance.rs`: per-caller
  concurrency lanes and the API-key rate limit.
- `src/domain/email_search.rs`: email filters and inbox scoping.
- `src/outbound.rs`: the OpenSearch query builders.

## Scope

- Not here: indexing and backfill → `services/search_processing_service`,
  `crates/opensearch_client`; the hosting binary → `document_storage_service`.
- Chat and channel names are searched in Postgres (`name_search`); every
  other type name-searches in OpenSearch.

## Boundaries

- Depends on: `opensearch_client`, `models_opensearch`, `entity_access`,
  `crm`, `calendar_events` (domain only), `contacts` (ports only),
  `rate_limit`.
- Used by: `document_storage_service`, via `search_service_client`.

## Recipes

- New searchable type: `src/api/search/<type>.rs` → `src/outbound.rs` →
  `src/api/search.rs` → `src/openapi.rs` →
  `src/api/search/simple/simple_<type>.rs` if AI tools need it.

## Checks

- `cargo test -p search_service` (needs a live DB; `SQLX_OFFLINE` unset).
- OpenSearch-backed tests are ignored: set `SEARCH_TEST_OPENSEARCH_URL` (set
  up per `crates/opensearch_client/AGENTS.md`) and pass `--ignored`
  (`src/api/search/simple/simple_unified/test/delegated_inbox.rs`).

## Gotchas

- Spans and logs never carry what the user typed (query, terms, names):
  record sizes and enums. Add unified fields in
  `simple_unified::unified_search_span`, which a test reads back.
- Search never returns trashed items: enrichment drops them, so
  `/search/simple` (unenriched) is not covered.
- Every term is ANDed, so a term the tokenizer analyzes to nothing empties the
  search: route new term handling through `terms::drop_wordless_terms`.
  Short-term bounds live in the query builders; measure before loosening.
- Phrase quotes may be curly (`terms::is_phrase_quote`); the web's
  `straightenQuotes` must change with it.
- Each operator parser has a `typed_operators.json` beside it that the web
  (`apps/web/src/features/email-view/search/email-search-operators.ts`,
  `apps/web/src/features/next-soup/core/search-operators.ts`) also checks:
  change parser, fixture and web together. Operator 400s are not errors.
- Dynamic document term matching (`enable-dynamic-search-term-matching`) is
  carried in the unified cursor, so a page never switches mode mid-search.
- `merge_unified_page` sorts stably by time alone; a tiebreak of its own
  breaks each source's cursor
  (`src/api/search/simple/simple_unified/test/paging.rs`).
- Scope email by inbox `link_id` (own plus delegated), never by owner
  `user_id`; inboxes being disconnected (`deleting_at`) drop out at once.
  Labels match only in inboxes the caller owns or manages.
- Calendar enrichment is the only access gate for event hits; non-holders get
  no conference link. Row labels come from one `CalendarEventLabelReader`
  read per search, and missing labels mean unknown, never "not theirs".
- CRM search authorization reads the primary pool (`crm_db`) so replica lag
  cannot undo a member revocation.
- Lanes are per process; the API-key bucket is the cross-process bound and
  is sized from production traces: measure before tightening it.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Guide: `docs/agent-guide/search.md`
