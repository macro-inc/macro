# opensearch_client

The typed client for Macro's OpenSearch indices: each entity's document
shape, upserts, deletes and the unified search. What to index and when belongs
to `crates/search/search_service` and `services/search_processing_service`.

## Gotchas

- Wrap public requests in `retry::resend_on_lost_connection` (HTTP/2 shares one
  connection) with idempotent resends; put `instrument(err)` on the public
  method, not the inner one.
- `_bulk` answers 200 while failing items: classify item by item (`upsert::classify_bulk_response`).
- Emails are written only by `write_email_documents`, by id with an
  `external_gte` version: never `_update`, `_update_by_query` or
  `_delete_by_query` them, nor force a refresh per event. Agent-session writes
  carry `external_gte` too, never wait for a refresh, and name the children
  they change as pending before trusting `indexed_messages`.
- Reach chat messages and call segments through `parent_id` or `has_parent`, never a term on the parent's `entity_id`.
- Name hits only through `entity_name_clause`: named clauses rerun in the
  fetch phase, and naming a `has_child` clause costs seconds.
- A top-level `range` on a date field breaks highlighting; use a nested range
  or a doc-values script (`emails::sent_between_query`).
- `_source` filters don't reach inner hits: name `source_fields` on every
  `has_child` join. Inner hits share `INNER_HITS_PER_RESULT`.
- Build child term queries with `query::child_content_query`, others with
  `query::create_query`. Single words prefix-match as `match_bool_prefix`;
  `match_phrase_prefix` caps expansions and drops matches.
- `DocumentQueryBuilder::email_attachment`: `Some(true)` filters `is_email_attachment` on `true`, `Some(false)` `must_not`s `true` (never filters `false`, so pre-field parents match); relies on `search_processing_service`'s attachment backfill.
- Email terms: addresses and domains form their own group, syntax is escaped,
  and searches past `MAX_TERM_CLAUSES` use the compact form to stay under the
  1,024-clause limit. An excluded term is a `must_not` of exactly the query
  the term would run.
- Channel `links` use the `pattern` analyzer: keep the 2 KB cap and the `_` →
  U+FF3F rewrite (`channels::link_for_index`). Changing `content_text` needs a
  new index version and a full reindex.
- Pages use `search_after` over time, `entity_id`, then `message_id` with missing `_first`; keep `_first`.
- Requests time out after 5m: long deletes start a background task once and reconnect by `X-Opaque-Id`, never resend.

## Checks

- Search builder changes merge only with `tests/content_search` passing
  (`test = false`; it needs empty indices): run `infra/local/opensearch`,
  create indices with `infra/stacks/opensearch/helpers/scripts/create_indices.ts`,
  then `SEARCH_TEST_OPENSEARCH_URL=http://127.0.0.1:<port> just rust-test -p
  opensearch_client --test content_search`. A new matching rule updates
  `tests/content_search/oracle.rs`.
