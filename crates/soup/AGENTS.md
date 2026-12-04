# soup

## What it is

Backs Home, Recent, the work and notified feeds, and GraphQL Soup: one
filtered, sorted, grouped, paginated query across many entity types
(documents, channels, chats, calendar events, agent sessions, databases,
forms, rows, initiatives, CRM records, ...).

## Start here

- `src/domain/service.rs`, `src/domain/ports.rs`: the query service and ports.
- `src/domain/models.rs`, `src/domain/models/sort.rs`,
  `src/domain/models/exclusions.rs`: items, sorts/cursors, nil-id pins.
- `src/outbound/pg_soup_repo.rs`: the Postgres repo, one module per kind;
  its `expanded` modules hydrate, `unexpanded` ones return ids.
- `src/outbound/pg_soup_repo/candidate_gates.rs`: access-gate SQL shared by
  every kind; changing it changes what every kind can return.
- `src/outbound/pg_soup_repo/attention.rs` + `attention/*.sql`: the attention
  candidates behind Home's work feed and the notifications inbox.
- `src/inbound/axum_router.rs`, `src/inbound/toolset/list_entities.rs`.

## Scope

- Not here: entity create/edit (each entity's crate); cache projection →
  `soup_filter_projection`; realtime patches → `soup_realtime`.
- `ListEntities` includes agent sessions and excludes legacy chats.

## Checks

- `cargo test -p soup --features outbound` (needs local MacroDB;
  `SQLX_OFFLINE` unset).
- `cargo clippy -p soup --no-default-features` and `--features ports`: most
  dependents build without `outbound`, so gate helpers on the feature their
  callers compile under.
- After query changes: `nix develop --command just prepare_db`.

## Gotchas

- Planner fences are load-bearing: keep every `OFFSET 0` fence and
  `PER_CANDIDATE` `EXISTS` (property-edge GIN arms, named-id document arms,
  option membership, notified lateral lookup, id-list gates). Removed, plans
  flipped to whole-table scans under stale statistics.
- Dynamic arms match `entity_access.source_id = ANY(<bound ids>)`, not a join
  to `user_source_ids`. Postgres 14 hashes `= ANY` only over a constant array:
  measure any gate change on a viewer with thousands of sources, on a
  production-size seed with production statistics.
- Compare ids as uuids behind a guarded cast; never `id::text = ...` or
  `team_user.team_id::text` (no index serves it).
- Write database access as one `IN (... UNION ...)`, never an `OR` of two
  `IN`s (scans every database).
- Calendar access is `owner_id = $1 OR source_link_id = ANY(ARRAY(...))` so
  both sides index.
- `attention/*.sql` (`query.sql`, `pending*.sql`, `own_work_latest*.sql`)
  change together; tests check known-item reads match the whole feed and a
  probe's cost stays flat. Thread keying follows
  `crates/attention_feed/src/domain/keying.rs`. `attention_unread.rs` runs for every viewer: keep
  its reads bounded.
- A source pinned to the nil id runs no statement; prove a new pin impossible
  the same way, and keep `nil OR real id` legs.
- `source_items` (flag `with_source_items_enabled`) must return the same pages
  as the item tables; tests run every case on both. Never restate the source
  rule in SQL. See `SOURCE_ITEMS_ROLLOUT.md`.
- CRM visibility needs effective per-member CRM access (primary-backed), not
  team membership. A rejected `crm_domains` scope leaves email out of the page;
  never drop just the failing domains. Email-rule resource failures stay 503.
- Agent sessions by id honour thread and link-share grants as `entity_access`
  does; lists hide `hidden` sessions except to followers
  (`notified::agent_session_gate`).
- Name sorts use `COLLATE "und-x-icu"` to match the web's `compareSoupNames`;
  date-only values read in the viewer's zone (`read_whole_days_in`).
- Never change deployed timestamp cursor encodings.
- Don't widen `unexpanded` to hydrate; add an `expanded` path.
- Inbound adapters cap page size (500); email and CRM-contact legs cap the
  merged page at 500.

## Related

- Skills: `database-core`, `query-writing` · Rules: `.agents/rules/rust/db.md`,
  `.agents/rules/rust/architecture.md`
