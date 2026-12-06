# soup

One filtered, sorted, grouped, paginated query across many entity types,
behind Home, Recent, the work and notified feeds and GraphQL Soup.
`pg_soup_repo/candidate_gates.rs` is the access-gate SQL every kind shares:
changing it changes what every kind can return. `ListEntities` includes agent
sessions and excludes legacy chats. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p soup_core -p soup_inbound -p soup_outbound --features outbound` (local MacroDB).
- `cargo clippy -p soup_core -p soup_inbound -p soup_outbound --no-default-features` and `--features ports`: most
  dependents build without `outbound`, so gate helpers accordingly.
- After query changes: `nix develop --command just prepare_db`.

## Gotchas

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
  `crates/search/feeds/attention_feed`. `attention_unread.rs` runs for every viewer: keep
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
- A document filter that names email-attachment participants (CRM Files)
  starts its document arm from the documents it names
  (`dynamic/document_candidates.rs`): ids plus `document_email_participants`
  under its domains and addresses. Up to `EACH_CANDIDATE_LIMIT` candidates
  each check their own grants behind a fence; above it, the arm joins them
  with the caller's access. The whole filter still runs on every candidate,
  so the projection is a superset: never read it without the filter's chain
  recheck. A new write that can link a document to a message or a message to
  a contact needs a locking trigger on the projection.
