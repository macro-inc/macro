# soup

One filtered, sorted, grouped, paginated query across many entity types,
behind Home, Recent, the work and notified feeds and GraphQL Soup.
`pg_soup_repo/candidate_gates.rs` is the access-gate SQL every kind shares:
changing it changes what every kind can return. `ListEntities` includes agent
sessions and excludes legacy chats.

## Checks

- `cargo test -p soup --features outbound` (local MacroDB).
- `cargo clippy -p soup --no-default-features` and `--features ports`: most
  dependents build without `outbound`, so gate helpers accordingly.
- After query changes: `nix develop --command just prepare_db`.

## Gotchas

- Decode completion from stored categories after the unexpanded page limit; expanded/by-ID reads share bounded closed IDs without per-row lookup. `IncludeCbmAtmNc` excludes completed/canceled, not unknown.
- Match task Status filters and facts to singleton selections via `status_option_id`; retain multiselect and indexable JSON membership.
- Resolve closed IDs once per repeatable-read request (read 101 system options, reject over 100); bind before document IDs, skip unrelated filters, replace A/B guard before custom writes.

- Planner fences are load-bearing: keep every `OFFSET 0` fence and
  `PER_CANDIDATE` `EXISTS`; removed, plans flip to whole-table scans under
  stale statistics.
- Dynamic arms match `entity_access.source_id = ANY(<bound ids>)`, not a join
  to `user_source_ids`: Postgres 14 hashes `= ANY` only over a constant array.
  Measure gate changes on a viewer with thousands of sources, on a
  production-size seed with production statistics.
- Compare ids as uuids behind a guarded cast, never `id::text = ...`. Database
  access is one `IN (... UNION ...)`, never an `OR` of two `IN`s. Calendar
  access is `owner_id = $1 OR source_link_id = ANY(ARRAY(...))`.
- `attention/*.sql` change together; tests check known-item reads match the
  feed and a probe's cost stays flat. Thread keying follows
  `crates/attention_feed`. `attention_unread.rs` runs for every viewer: keep
  its reads bounded.
- A source pinned to the nil id runs no statement; prove a new pin impossible
  the same way, and keep `nil OR real id` legs.
- `source_items` (`with_source_items_enabled`) must return the same pages as
  the item tables; tests run both. Never restate the source rule in SQL
  (`SOURCE_ITEMS_ROLLOUT.md`).
- CRM visibility needs effective per-member CRM access, not team membership. A
  rejected `crm_domains` scope leaves email out of the page; never drop just the
  failing domains. Email-rule resource failures stay 503.
- Agent sessions by id honour thread and link-share grants; lists hide `hidden`
  sessions except to followers.
- Name sorts use `COLLATE "und-x-icu"` to match the web's `compareSoupNames`;
  date-only values read in the viewer's zone. Never change deployed timestamp
  cursor encodings.
- Don't widen `unexpanded` to hydrate; add an `expanded` path.
- Page size caps at 500, including merged email and CRM-contact legs.
