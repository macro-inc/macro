# graphql_soup

## What it is

Backs Soup (the app's unified entity lists and search): the Soup GraphQL types,
inputs, loaders and resolvers. The composed schema (root query, viewer, SDL)
lives in `crates/complete_graph`, whose schema conventions apply to every type
here.

## Start here

- `src/resolvers.rs`: `resolve_soup`, `resolve_soup_updates` and the by-id reads.
- `src/inputs.rs`: Soup inputs, sorts and `SoupContinuationCursor`.
- `src/loaders.rs`: `SoupItemLoader`, `PrimarySoupItemLoader` and page prefetch.
- `src/lane_list.rs`: sync-stream pages served from a lane's ordered list.
- `src/share_provenance.rs`: the per-operation `shareProvenance` loader.

## Scope

- Owns: Soup's GraphQL surface (`soup`, `groupSoup`, `soupUpdates`, by-id reads).
- Not here: the schema root and conventions → `crates/complete_graph`; Soup's
  queries → `crates/soup`; filter input parsing → `crates/graphql_soup_filter_input`.

## Boundaries

- Depends on: `soup`, `entity_access`, `macro_authorization`, `item_filters`,
  `graphql_common`, `graphql_email`, `graphql_soup_filter_input`.
- Used by: `complete_graph`, `soup_sync_stream`, `soup_filter_cache_adapter` and
  other `graphql_*` crates.

## Checks

- `cargo test -p graphql_soup` (`SQLX_OFFLINE` unset).

## Gotchas

- By-id reads follow the REST rules, not list scope: email threads resolve
  through entity-access view receipts (also in `src/mutation_thread.rs`), and a
  channel by id returns any named channel the viewer can open, joined or not.
  Joined-only lists must still filter on `isParticipant`.
- `channelReads: PRIMARY` admits only bounded channel directory pages
  (`SoupRequest::is_channel_directory_page`) and errors without
  `PrimaryChannelSoup` in request data; never fall back to the replica. Type that
  data by the schema's service, or the lookup misses.
- `soup.page` records `outcome`, never error text: errors carry submitted filter
  values.
- Build `AgentSessionEntityLoader` and `PrimarySoupItemLoader` with `::new`,
  which rechecks the viewer's team; otherwise a session's PR state reads null and
  overwrites the client cache.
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
- On `soupUpdates`, a successful lookup with no visible item yields a tombstone.
- `PROJECT` grouping uses the Project property; legacy folder ids are not keys.

## Related

- Docs: `crates/complete_graph/AGENTS.md`, `crates/soup/AGENTS.md`
- Rules: `.agents/rules/rust/db.md`
