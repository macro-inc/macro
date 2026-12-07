# search_service

The OpenSearch-backed search API (per-type search and unified search across types),
mounted into `document_storage_service`, not run standalone. Indexing and backfill →
`services/search_processing_service`, `crates/clients/vendors/opensearch_client`. Chat and channel names
search Postgres (`name_search`); every other type name-searches OpenSearch. Guide:
`docs/agent-guide/search.md`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- New searchable type: `src/api/search/<type>.rs` → `src/outbound.rs` →
  `src/api/search.rs` → `src/openapi.rs` → `simple/simple_<type>.rs` if AI tools need
  it. The simple shape AI tools use is kept in sync with the full one by hand.

## Checks

- `cargo test -p search_service_core -p search_service_inbound -p search_service_outbound`
  (live DB; unset `SQLX_OFFLINE`). Ignored tests need `SEARCH_TEST_OPENSEARCH_URL`;
  see `crates/clients/vendors/opensearch_client/AGENTS.md`.

## Gotchas

- Keep `status:backlog` exact-ID and Backlog in `status:open`; activate category search separately.
- Spans and logs never carry what the user typed: record sizes and enums. Unified
  fields go in `simple_unified::unified_search_span`, which a test reads back.
- Search never returns trashed items: enrichment drops them, so unenriched
  `/search/simple` is not covered.
- Every term is ANDed, so a term the tokenizer analyzes to nothing empties the search:
  route term handling through `terms::drop_wordless_terms`. Measure before loosening
  the short-term bounds in the query builders.
- Split with `split_operator_terms`. A term quoted from its start (`"OR"`, `"from:me"`,
  `"-draft"`, `TypedTerm::is_quoted`) is text to find: its quotes survive both operator
  readers and the minus, and `as_searched` drops them. Quotes may be curly
  (`terms::is_phrase_quote`), as in the web's `straightenQuotes`.
- Each operator parser has a `typed_operators.json` the web also checks: change parser,
  fixture and web together. Operator 400s are not errors.
- Dynamic term matching (`enable-dynamic-search-term-matching`) rides in the unified
  cursor, so a page never switches mode mid-search. `merge_unified_page` sorts stably by
  time alone; a tiebreak of its own breaks each source's cursor.
- Scope email by inbox `link_id` (own plus delegated), never owner `user_id`;
  disconnecting inboxes (`deleting_at`) drop out at once. Labels match only in inboxes
  the caller owns or manages.
- Calendar enrichment is the only access gate for event hits; non-holders get no
  conference link. Row labels come from one `CalendarEventLabelReader` read per search;
  missing labels mean unknown, never "not theirs".
- CRM search authorization reads the primary pool (`crm_db`) so replica lag cannot
  undo a member revocation.
- Lanes are per process; the API-key bucket is the cross-process bound, sized from
  production traces: measure before tightening it.
