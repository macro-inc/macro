# opensearch_client

## What it is

Search: the typed client for Macro's OpenSearch indices. It owns each entity
type's document shape, upserts and deletes, and the unified search across
documents, emails, channel messages, chats, agent sessions, calendar events,
calls and projects.

## Start here

- `src/lib.rs`: `OpensearchClient` construction.
- `src/upsert/<entity>.rs`, `src/delete/<entity>.rs`: what each indexer writes.
- `src/search/builder.rs`, `src/search/unified.rs`: the unified search request.
- `src/search/emails/terms.rs`: how Mail search terms become clauses.
- `src/retry.rs`, `src/error.rs`: resends and error classification.

## Scope

- Owns: index document shapes, request/response mapping, unified search.
- Not here: the query DSL → `crates/opensearch_query_builder`; what to index
  and when → `crates/search_service`, `services/search_processing_service`.

## Recipes

- Index a new entity: `src/<entity>.rs` → `src/upsert/<entity>.rs` and
  `src/delete/<entity>.rs` → `src/search/<entity>.rs` if it needs its own
  search → wire it into `services/search_processing_service`.

## Checks

- `cargo test -p opensearch_client` with OpenSearch running
  (`crates/opensearch_query_builder/docker-compose.yml`).
- Search builder changes merge only with `tests/content_search` passing
  (`test = false`; it needs empty indices). Run `infra/local/opensearch`
  single-node, create the indices with
  `infra/stacks/opensearch/helpers/scripts/create_indices.ts`, then
  `SEARCH_TEST_OPENSEARCH_URL=http://127.0.0.1:<port> cargo test -p opensearch_client --test content_search`.
  A new matching rule updates `tests/content_search/oracle.rs`.

## Gotchas

- Wrap every public method's request in `retry::resend_on_lost_connection`
  (HTTP/2 multiplexes one connection) and keep each resend idempotent. Put
  `instrument(err)` on the public method, not the retried inner one.
- `_bulk` answers 200 while failing items: classify item by item
  (`upsert::classify_bulk_response`).
- Email documents are written only by `write_email_documents`: by id, with an
  `external_gte` version. Never `_update`, `_update_by_query` or
  `_delete_by_query` them, and never force a refresh per event.
- Agent-session writes carry `external_gte` versions and never wait for a
  refresh; name the children you change as pending before trusting
  `indexed_messages`.
- Reach chat messages and call segments through `parent_id` or `has_parent`,
  never a term on the parent's `entity_id`.
- Name an entity's hits only through `entity_name_clause`: named clauses rerun
  in the fetch phase, and naming a `has_child` clause costs seconds.
- A top-level `range` on a date field breaks highlighting searches; use a
  nested range or a doc-values script (`emails::sent_between_query`).
- The request `_source` filter doesn't reach inner hits: name `source_fields`
  on every `has_child` join. Inner hits share `INNER_HITS_PER_RESULT`.
- Build child term queries with `query::child_content_query`, others with
  `query::create_query`. Single words prefix-match as `match_bool_prefix`;
  `match_phrase_prefix` caps its expansions and drops matches.
- Email terms: addresses and domains match as their own group
  (`terms::term_groups`), syntax is escaped (`terms::escape_syntax`), and
  searches past `MAX_TERM_CLAUSES` use the compact form to stay under
  OpenSearch's 1,024-clause limit.
- Channel `links` use the `pattern` analyzer: keep the 2 KB link cap and the
  `_` → U+FF3F rewrite (`channels::link_for_index`). Changing `content_text`
  needs a new index version and a full reindex.
- An excluded term is a `must_not` of exactly the query the term would run;
  `tests/content_search` checks it through `Case::left_out`.
- Pages use `search_after` over time, `entity_id`, then `message_id` with
  missing `_first`; keep `_first`. An index with several documents per entity
  maps its own id as `message_id`.
- Requests time out after five minutes: a delete that may run longer starts a
  background task once and is found again by `X-Opaque-Id`, never resent.

## Related

- Docs: `README.md`, `examples/`, `docs/runbooks/search-freshness.md`
