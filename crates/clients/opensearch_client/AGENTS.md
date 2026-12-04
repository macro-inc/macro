# opensearch_client

## What it is

Part of the Search feature. Typed client for Macro's search index:
per-entity-type upsert/delete and search for documents, emails, channel
messages, chats, agent sessions, calendar events, call records, and
projects.

## Start here

- `src/lib.rs`: `OpensearchClient` construction (URL + basic auth).
- `src/upsert/<entity>.rs` + `src/delete/<entity>.rs`: one pair per indexed
  entity type — the shape each indexer must produce.
- `src/search/builder.rs` + `src/search/unified.rs`: the cross-entity search
  request builder and the unified result model.
- `src/chat_message_repair.rs`: paging the chats index's message documents
  by message id and deleting them by id, for the deleted chat message repair
  in `services/search_processing_service`.
- `examples/`: runnable usage beyond the README.

## Scope

- Owns: index document shapes, OpenSearch request/response mapping, and the
  unified search query across entity types.
- Not here: the generic query DSL used to build those requests →
  `opensearch_query_builder`; the search arguments and hits callers pass and
  read (`UnifiedSearchArgs`, `SearchHit`, the search modes, the email text and
  label conditions, ...) →
  `opensearch_types::search`, re-exported here at their old paths, so a new
  field goes there and query building stays here (`UnifiedSearchQuery`);
  deciding what gets (re)indexed and when → `search_service`,
  `services/search_processing_service`.

## Boundaries

- Depends on: `opensearch_query_builder`, `opensearch_types`,
  `search_cursor_types`.
- Used by: `search_service`,
  `services/document_storage_service`, `services/search_processing_service`.

## Recipes

- Index a new entity type: add `src/<entity>.rs` (doc shape) →
  `src/upsert/<entity>.rs` + `src/delete/<entity>.rs` → a `src/search/<entity>.rs`
  query if it needs its own search endpoint → wire into
  `services/search_processing_service`.
- Property DATE filters use the existing nested `properties.date_value` epoch-millisecond projection; emit only supplied inclusive/exclusive bounds and use a negated nested exists query for missing dates.

## Checks

- `cargo test -p opensearch_client` (`SQLX_OFFLINE` unset; needs a running
  OpenSearch — see `crates/clients/opensearch_query_builder/docker-compose.yml`).
- A change to the content or name search builders (`src/search`, or the
  `opensearch_query_builder` queries they use) merges only with
  `tests/content_search` passing. It seeds documents, chats and calls
  through the upsert paths, runs `search_unified`, and compares each search
  with the matches its rules select over `_analyze` tokens (`oracle.rs`; the
  cases and the rule each checks are in `fixtures.rs`). A new matching
  rule changes its oracle in the same change. It needs an OpenSearch whose
  search indices are empty, so plain `cargo test` skips it (`test = false`);
  CI runs it whenever this crate is selected. Locally, on a free port:
  `docker build -t search-opensearch infra/local/opensearch`, `docker run -d
  -p 127.0.0.1:<port>:9200 -e discovery.type=single-node search-opensearch`,
  then in `infra/stacks/opensearch/helpers` `bun install --frozen-lockfile`
  and `ENVIRONMENT=local DRY_RUN=false OPENSEARCH_URL=http://127.0.0.1:<port>
  OPENSEARCH_USERNAME=admin OPENSEARCH_PASSWORD=admin bun run
  scripts/create_indices.ts` (the node has no security plugin; the helper
  only needs the credentials set), and
  `SEARCH_TEST_OPENSEARCH_URL=http://127.0.0.1:<port> cargo test -p
  opensearch_client --test content_search`. A search the test keeps for a
  known bug is `#[ignore = "known bug: ..."]`; the fix removes the ignore.
  `tests/content_search/email_operators.rs` runs the same way and checks the
  conditions typed Mail search operators become (`EmailTextCondition`,
  `EmailLabelCondition`, excluded threads, sent bounds), the inboxes and
  shared threads a search reaches (`inbox_link_ids`, by inbox, never by
  owner), an address beside a word, hyphenated and punctuated words in email
  text and searches at the term cap inside the unified request; it needs the
  emails index empty too. `tests/content_search/entity_kinds.rs` seeds one
  item of every kind and checks one search of all of them returns each hit
  as its own kind; it needs every search index empty.
- On a cluster whose host disk is past the high watermark, a local node
  refuses to create the indices (`index_create_block_exception`); on your
  own test node, set `cluster.routing.allocation.disk.threshold_enabled` to
  false and clear `cluster.blocks.create_index` before creating them.

## Gotchas

- The unified search tells a hit's entity by the clause name it reports in
  `matched_queries`. Name an entity only through `entity_name_clause`, a
  filter on its own index: OpenSearch rewrites every named clause again in
  the fetch phase, and naming the clause that holds the search reran each of
  its `has_child` joins there, seconds per search of several words.

- A top-level `range` on a date field fails the whole unified search
  (`unsupported_operation_exception` in the fetch phase) whenever the plain
  highlighter has a populated field to highlight, on OpenSearch 3.5 and
  whether the field is indexed or doc values only. A range inside a `nested`
  query (document date properties) is safe. Email sent bounds are therefore a
  script over the doc values (`emails::sent_between_query`).

- Map a failed `.send()` with `OpensearchClientError::request_failed` and a
  failed body read with `deserialization_failed`. Both take an
  `OpensearchOperation`: add a variant for a new request rather than passing a
  name. `request_failed` classifies the cause as a `TransportFailure` (timeout,
  connect, connection closed, other) and keeps the full source chain in
  `details`; reqwest's `Display` alone drops the cause. A body cut off by a
  transport failure also becomes `RequestFailed`, not `DeserializationFailed`.
- Workspace feature unification enables reqwest's HTTP/2, so every request
  from one process multiplexes over one connection, and a recycled connection
  fails them all at once. Wrap each public `OpensearchClient` method's request
  in `retry::resend_on_lost_connection`, which resends twice on a connection
  closed or refused before a complete response, never on a timeout or an
  error status. Every resent request must be safe to resend: a read, or a
  write by explicit id or by query. Starting a background task is not, so
  `start_email_link_delete` sends it once and, when the connection drops,
  looks for the task by its `X-Opaque-Id` instead.
- Put `instrument(err)` on the public method, not the inner function it
  retries, so a recovered attempt does not record an error span.
- Requests time out after five minutes (`REQUEST_TIMEOUT`). A delete that can
  run that long, such as a whole mailbox, starts a background task
  (`start_email_link_delete`) and reads its progress from `_tasks`
  (`email_delete_task`, a raw request because the typed tasks API is behind
  the `opensearch` crate's `experimental-apis` feature). The task's throttle
  applies to that task alone; callers bound how many run at once.
- Email documents are written only by `write_email_documents`: one `_bulk`
  of index and delete actions by id, each carrying the caller's version as
  `external_gte`. Keep every email write versioned and by id: a partial
  `_update` refuses version parameters, `_update_by_query` and
  `_delete_by_query` cannot carry one, and an unversioned write bumps the
  document's version by one, after which an older writer's write applies
  again. `classify_versioned_bulk_response` counts a 409
  `version_conflict_engine_exception` as `refused_stale` (a later writer got
  there first), a delete that found nothing as deleted, and fails the call on
  any other item failure. A message's copies under other threads are found
  with `email_message_documents`, which sees only refreshed documents, then
  deleted by id; nothing forces a refresh. A forced refresh per event
  refreshes every shard of the index, and a run of such events stalls their
  partition. The fence needs the index to remember deletes: `gc_deletes` 15m
  on the emails index.
- OpenSearch answers `_bulk` with 200 while failing items, for a full write
  queue (429) as for a mapping error. Classify every bulk answer item by item
  (`upsert::classify_bulk_response`): any failed item fails the call with
  `BulkItemsFailed`. `OpensearchClientError::refusal()` tells a caller to back
  off; it also reads the status and `error.type` from the body an `Unknown`
  error keeps.
- Agent-session writes never wait for a refresh. A search sees only refreshed
  documents, so delete what you know by id first and leave those ids out of
  the sweep's search, which finds the leftovers to delete by id. The parent's
  `indexed_messages` record (child id to content hash) and `pending_messages`
  (children being changed, not yet confirmed) are read with a real-time GET,
  so they are current without a refresh. Never trust a record
  without first naming the children you change as pending. Every agent-session
  write and delete carries `ReconcileAgentSessionArgs::version` as an
  `external_gte` version (a session delete carries its own lease's). A 409
  means the document holds a later version, not that the later reconcile
  finished: the request fails; a live event's retry runs under a new lease,
  and a backfill stops and is rerun. A delete creates a missing index even with `require_alias`, so
  the reconcile and the session delete first read the parent, which fails on a
  missing index or alias.
- Chat messages and call segments carry their own id in `entity_id` and no
  parent fields such as `channel_id`; only their join field names the
  parent. A delete or update of a chat or call reaches its children with
  `parent_id` (or `has_parent` on a parent field), never a term on the
  parent's `entity_id`. The ignored tests in `delete/chat/test.rs` and
  `delete/call_record/test.rs` check this on a scratch copy of the live
  `chats` and `call_records` mappings.
- The request-level `_source` filter does not reach `has_child` inner hits:
  each one returns the child's whole document unless its `InnerHits` names
  `source_fields`. Every join query names the fields its hit's `_source`
  struct decodes; do the same for a new one, or each child comes back with
  its full `content`.
- Fetch time and response size follow the number of inner hits returned,
  because the plain highlighter re-analyses each one. The content clauses
  of a document, chat, agent session or call share one budget per result
  (`INNER_HITS_PER_RESULT`, divided by `split_inner_hits_budget`), so a
  result carries at most that many matches, not every match; do not give
  each term its own.
- Build a `has_child` clause's per-term query with `query::child_content_query`
  and any other field's with `query::create_query`. A partial term that is
  one word (by the UAX #29 word boundaries the standard tokenizer uses) of
  three or more characters matches as `match_bool_prefix` of that word, not
  `match_phrase_prefix`: OpenSearch expands a phrase prefix again for every
  inner hit of every returned parent, and keeps only the first
  `max_expansions` terms of the shard, so words past them never match. Pass
  the word, not the term: `match_bool_prefix` reads a last token followed by
  punctuation (`con.`) as finished. A word counts as one only with nothing
  but ASCII punctuation around it and at most 255 characters (the
  tokenizer's longest token). Several words (`e-mail`, a Thai run the
  tokenizer keeps whole but UAX #29 splits), a word next to an emoji, and,
  outside content, words under three characters keep the capped
  `match_phrase_prefix`; OpenSearch has no phrase prefix that keeps every
  match.
- An address or a domain in an email search, which is any term with an `@` or
  a dotted name (`example.com`, `node.js`), matches apart from the words beside
  it, and the words match together, all in the address fields or all in the
  text fields (`emails::terms::term_groups`). Never match each word apart: one
  that is in many addresses, such as the name of the searcher's own domain,
  would match nearly every message, and one the analyzer drops (`½`) would
  match none. Regexp input that uses syntax stays one group.
- Email text terms go into one `simple_query_string`
  (`emails::terms::build_text_query_string`), where a `term*` prefix is not
  analyzed: `follow-up*` looks for one token `follow-up`, which the index
  never holds. A term of one word with ASCII punctuation around it
  (`follow-`, `Re:`, `-lunch`) matches by that word alone, as a prefix or,
  under three characters, as the whole word; one `single_word` does not count
  (a Devanagari word with a virama) is an uncapped `term*` too. Any other
  partial term is a query the analyzer reads (`terms::analyzed_prefix`): a
  phrase prefix when it is certainly several tokens (`follow-up`, `東京都`),
  otherwise an all-words `match_bool_prefix` (`CO₂`, a Thai run, `lunch🎉`).
  Never give `match_phrase_prefix` a term the tokenizer may read as one token
  (`CO₂` is `co`): it becomes a clause per word that shares the prefix, up to
  256 in each field. Everything a `simple_query_string` would read as syntax
  is escaped (`terms::escape_syntax`): unescaped, the address clause of
  `-lunch` was NOT `lunch` and matched every other message. Only regexp input
  keeps its punctuation.
- OpenSearch refuses a query of more than 1,024 clauses on an index shard
  (`too_many_nested_clauses`). A search of email alone then fails with a 500,
  and a search of several kinds answers without the email hits. An email term
  is a clause per token in each field where it is neither quoted nor a prefix
  (`terms::clauses`), so a search whose terms cost more than
  `terms::MAX_TERM_CLAUSES` is built in the compact form, which quotes every
  term that is not a prefix. Keep whole addresses and their `.parts` in
  separate clauses (`terms::addresses_query`): a pattern for one costs a
  clause in each field of the other and never matches there.
  `email_operators.rs` runs every shape of term up to the cap of 50 terms. A
  `has_child` clause counts as one in its parent's query and has its own
  limit.
- Channel messages carry their link URLs in `links` (up to the query, at
  most 2 KB each), analyzed by the built-in `pattern` analyzer,
  which splits a host into its names (`app.sketchpad.example` -> app,
  sketchpad, example); `content_text` keeps a host whole, so a site name
  inside a subdomain never matched. A built-in analyzer needs no analysis
  settings, so the field was added to the live index in place; a change to
  `content_text` would need a new index version and a full reindex. `pattern`
  has no maximum token length, so a link longer than Lucene's 32,766-byte
  term would fail its whole document: keep the cap. Each content term also
  matches `links` (`query::link_query`): its words split the same way and
  matched by `create_query`'s rules (several words in order, as a capped
  phrase prefix), with a leading `http`, `https` or `www` left out. A term of only
  those, `com`, `org`, `net` or the start of one, matches no link (on dev
  `com` alone was in 182 of 228 messages' links), and neither does one with a
  non-ASCII letter, which `pattern` would split into looser ASCII pieces. A
  hit matched only there takes its `links` highlight as its content snippet
  (`parse_highlight_hit`), as `source_names` stands in for a calendar name.
  `pattern` keeps `_` inside a word, so the upsert writes each `_` of a link
  as U+FF3F, which it splits at (`channels::link_for_index`), and a `links`
  snippet turns it back (`link_as_written`): `wiki/Solar_System` is `solar`,
  `system`. `link_query` splits a term at `_` too, and a term with `_` inside
  a word also matches the word whole, as links written before hold it. The
  indexer ends a URL at fullwidth punctuation, so no link holds U+FF3F as
  written.
  `tests/content_search/channel_links.rs` checks it against a real index.
- A word a minus leaves out (`UnifiedSearchArgs::excluded_terms`) is a
  `must_not` of exactly the query it would run as one of the index's terms
  in the search's mode: a `has_child` without inner hits for chunks,
  messages and segments (with the role or speaker filter a term carries),
  `create_query` on a name or title, the content fields and links for a
  channel message. Email turns it into Mail's excluded text condition over
  every part. Build a new index's terms so that the same query leaves a
  word out; `tests/content_search` checks it through `Case::left_out`.
- Unified content search and find in a channel page with `search_after` over
  `updated_at_sort`: time descending, then `entity_id`, then `message_id`
  (missing `_first`), and the cursor carries the last hit's
  `SearchHit::hit_id`, or `MISSING_HIT_ID` for a hit without one, which sorts
  before it. Keep `_first`: `_last` returns that hit again on the next page,
  and a custom missing value drops the term ordinal comparison. An index that
  holds several documents per `entity_id` (a channel's messages, an email
  thread's) ties on the first two keys within a millisecond, and without its
  own id in the last key a page that ends inside the tie skips the rest. A new
  index of that shape maps its per-hit id as `message_id` (keyword, doc
  values) and returns it from `hit_id`; `tests/content_search/cursor_ties.rs`
  pages through such ties. A hit's `updated_at` is the time that sort gives
  it (an email's sent time, else its updated time), and a hit with neither
  mints its cursor at 0, where the sort script puts it: a cursor at any other
  time resumes somewhere else, and one at the current time starts over.
- Document content has two matching shapes (`DocumentTermMatching`). `All`
  is one `has_child` per term: every term somewhere in the document, each a
  prefix. `Dynamic` is one `has_child` for queries of three or more terms:
  most non-stopword terms in the same chunk, only the last term a prefix.
  It both adds and removes matches (terms scattered over several chunks no
  longer match), so callers opt in per request.

## Related

- Docs: `README.md`, `examples/`
