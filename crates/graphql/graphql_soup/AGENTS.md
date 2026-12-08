# graphql_soup

Soup's GraphQL surface (`soup`, `groupSoup`, `soupUpdates`, by-id reads): types,
inputs, loaders and resolvers. The composed schema and its conventions are
`crates/graphql/complete_graph`; Soup's queries are `crates/search/soup/soup`; filter input parsing
is `crates/graphql/graphql_soup_filter_input`.

## Checks

- `cargo test -p graphql_soup` (`SQLX_OFFLINE` unset).

## Gotchas

- Expose `dependentTasks` on task documents only; use `SoupEntityEdges::resolve_dependent_tasks` for authorization.
- `GraphqlSoupDocument.taskDependencies` is task-only and uses the composition-supplied request dependency loader; ordinary documents return null.

- By-id reads follow the REST rules, not list scope: email threads resolve
  through entity-access view receipts (also in `src/mutation_thread.rs`), a
  channel by id returns any named channel the viewer can open, joined or not
  (joined-only lists must still filter on `isParticipant`), and a CRM company
  by id resolves archived companies for team admins/owners through
  `CrmService::list_companies_for_soup` while lists stay active-only.
- `channelReads: PRIMARY` admits only bounded channel directory pages
  (`SoupRequest::is_channel_directory_page`) and errors without
  `PrimaryChannelSoup` in request data; never fall back to the replica. Type
  that data by the schema's service, or the lookup misses.
- `soup.page` records `outcome`, never error text: errors carry submitted
  filter values.
- Build `AgentSessionEntityLoader` and `PrimarySoupItemLoader` with `::new`,
  which rechecks the viewer's team; otherwise a session's PR state reads null
  and overwrites the client cache.
- Continuations re-send `timeZone`, `sortDirection` and `channelReads`; cursors
  carry only the position. Keep the `Simple` arm before `Property` in
  `SoupContinuationCursor`. `NOTIFIED_AT` and `TOUCHED_BY_ME` are descending
  only and not groupable.
- `SoupPage.stamps` holds each item's ordering time; keep it off entity types,
  which the normalized cache shares across pages.
- Insert `SoupPagePrefetch` only when the request's loaders cache, or entities
  load twice.
- Never put the share-provenance loader itself in WebSocket session data; each
  operation builds its own so a cancelled one stops its lookups.
- External chats are not hydrated by Soup; use the `/external-chats` API.
- On `soupUpdates`, a successful primary lookup with no visible call yields a
  tombstone for a former viewer. Other missing items are omitted.
- Yield an empty first batch after registering the viewer, so reconnect can
  start catch-up. Keep hard-deleted session tombstones over delayed updates
  in the same batch.
- `PROJECT` grouping uses the Project property; legacy folder ids are not keys.
