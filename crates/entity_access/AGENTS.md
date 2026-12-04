# entity_access

## What it is

Shared infrastructure used across nearly every feature: entity access
control for cloud storage, checking a user's or bot's access level to any
entity (documents, chats, projects, and more). One of the most widely
depended-on crates in the backend.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: `EntityAccessService` and
  the `AccessRepository` trait it's built on — one `get_<entity>_access`
  method per entity kind.
- `src/domain/models.rs`: `AccessLevel`, `RequiredPermission`,
  `EntityAccessReceipt` — the typed receipt proving a checked access level.
- `src/inbound/axum_extractors.rs`: Axum extractors that resolve a receipt
  from the request (feature `inbound`).
- `src/outbound/pg_access_repo.rs`: the Postgres adapter (feature `outbound`).
  Form Edit/Owner grants Edit on the backing database; form View grants
  database View only when that form shares its responses.
- `src/bin/explain_access.rs`: CLI to explain why a user has (or lacks)
  access to an entity (feature `explain_binary`).

## Scope

- Owns: read-side access-level checks and their `EntityAccessReceipt` proof
  type.
- Not here: writing/propagating access grants (project moves, sharing
  updates) → `crates/entity_access_management`; the raw `entity_access` table
  queries → `crates/entity_access_db_utils`.

## Boundaries

- Depends on: `model-entity`, `model_owner`, `models_entity_access_management`,
  `models_permissions`, `macro_user_id`, `bot_id`.
- Used by: nearly every domain crate that authorizes a request (`documents`,
  `chat`, `projects`, `crm`, `forms`, `databases`, `channels`, `agent_session`,
  `graphql_*` crates, and most services) — a signature change here ripples
  widely; check callers first.

## Recipes

- Add an entity kind's access check: `src/domain/ports.rs`
  (`AccessRepository` method) → `src/domain/service.rs` → `src/outbound/pg_access_repo.rs`.
  If its users are exactly its `entity_access` grants, also list it in
  `GRANT_AUDIENCE_KINDS` (`src/domain/service.rs`) so bulk lookups group it; otherwise
  it falls back to one lookup per entity.
  Initiative patch audiences also include the owner's current team when the
  initiative's link is `TEAM`, matching Soup's `initiative/by_ids.sql`.
  Route single and batched initiative audiences through the same current read.
- Debug a specific grant: `cargo run -p entity_access --bin explain_access
  --features explain_binary`.

## Checks

- `cargo test -p entity_access` (`SQLX_OFFLINE` unset; requires local
  MacroDB — `just setup_macrodb`).

The message sender extractor maps signed user `agent_id` attribution to a bot
receipt scoped to that same user and organization only for new posts. Reads,
edits, deletes, and reactions keep the caller identity; access policy remains in
the entity-access domain service.

## Gotchas

- `#![deny(missing_docs)]`.
- `EntityAccessReceipt<R: RequiredPermission>` is the only proof a caller
  checked access at the right level; domain code downstream (e.g.
  `entity_mutation`) takes a receipt, not a raw boolean/level.
- `get_documents_access` checks many documents in one statement
  (`queries/document_access/documents_access.sql`) and must answer each one as
  `get_document_access` does: change their sources together, and extend
  `test/documents_access.rs` and its fixture, which compare the two.
- `get_threads_access` checks many email threads in checks of at most
  `MAX_THREADS_PER_CHECK` (a Soup page), one at a time, each with a fixed
  number of statements (owned ids, then `get_thread_access`'s share
  statement and its CRM statement split into `CRM_CHUNKS` concurrent chunks,
  each evaluated per id) and must answer each thread as `get_thread_access`
  does: change their SQL together, and extend `thread_access/test/batch.rs`, which compares the two
  for every fixture viewer and thread. A failed share statement or CRM chunk
  lists only the threads it covered as failed, as `Unavailable` or `Internal`
  (classified as `AccessError` is), and the service refuses them with that
  variant; keep that, and never answer a failed thread from the statements
  that ran.
- Spans here never record a user id (a `MacroUserId` is an email): skip it.
  Checks record how many source ids they bound as `source_id_count`, through
  `user_source_ids` in the Postgres adapter and `domain::telemetry`; a caller
  wraps its checks in `observe_source_ids` to record the count on its own span,
  as `initiative.read` does. A new check that fetches source ids goes through
  `user_source_ids` so its span gets the count.
- `EntityAudienceLookup::get_entity_audiences` resolves many entities' users at
  once: kinds whose users are exactly their `entity_access` grants go through
  one grouped lookup (`queries/entity_audiences.rs`: grants, then team and
  channel members once per distinct source). CRM audiences always read current
  membership; other kinds and single ids use the cached per-entity
  `get_users_by_entity`. Keep it in step with
  `get_entity_users`. Channel rosters there are cached for 10 s per process
  (`get_channel_users`); `get_current_channel_users` reads one now, for a
  caller reacting to a membership change (`soup_realtime`).
  `get_current_entity_users` is the uncached single-entity read (grant kinds,
  with an initiative's TEAM link, and channels) for a caller comparing an
  audience around its own access change (document and initiative
  `lost_access`, Soup former accessors); `tests/current_entity_users.rs`
  proves it skips the cache and includes the TEAM link.
  `users_left_out` diffs those reads and names at most `MAX_NAMED_LEFT_OUT`
  users, so the event stays under the broker's size limit.
  Fresh rosters walk the active-membership index in 500-user pages inside
  one read-only snapshot so imports and membership changes reach every member.
  `tests/current_channel_users.rs` runs with that cache on.
- Resolve Soup call viewers with `get_call_list_viewers`: direct grants for
  standalone calls and direct, channel, and team grants for channel calls.
  Call share edits and deletions read this audience before changing grants.
- `get_user_source_ids` is cached for 10 s per process and concurrent misses
  for one user share one query through `single_flight`. A failure then arrives
  as `Arc<sqlx::Error>`; `anyhow_access_error` classifies both forms, so route
  new callers' errors through it.
- `ExternalChat` resolves ordinary entity-access/link/team grants through `external_chat_access_level`; its extractor reads `chat_id`.
- `get_entity_permissions` answers many entities for one signed-in user:
  every UUID document in two statements (`get_documents_access`), owned email threads in one,
  databases and forms one statement per kind (`get_databases_access`, `get_forms_access`, after
  the viewer's source ids, which `user_source_ids` reads on a cache miss), and
  anything else through the single-entity lookup. A database or form the batch finds no grant
  for (a public form) also falls back to the single-entity lookup. `get_documents_access` repeats the sources
  of `get_document_access`; change both together (`document_access/test.rs`
  compares their answers).
- `EntityAccessServiceImpl::for_one_query` gives a service for one read-only
  request: `get_entity_permissions` and `generate_document_view_access_receipts`
  then read each document's access once between them (DSS builds one per
  stream page for its permission and property loaders). Never keep one past
  that request; it would miss sharing changes.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
  · Skill: `cloud-storage-hexagonal-architecture`

- CRM company/contact receipts and audiences require current `team_user.crm_access` or an admin/owner role. Single, list and batched pipeline reads resolve fresh sharing sources so CRM denial removes only team grants; direct and channel grants remain. The email thread requester check is separate from contributor consent.
- CRM import checks (`generate_import_pipeline_receipt`,
  `get_import_crm_entity_permission_with_team`; SQL in
  `queries/import_access.rs`) return the caller's `team_user` membership with
  the entity's decision from one statement, so CRM can tell a team change or
  lost CRM access from an entity the caller cannot see. They must decide the
  entity as `get_pipeline_access` / `get_crm_company_access` /
  `get_crm_contact_access` do: change them together
  (`test/import_access.rs` compares them). Only `EntityAccessServiceImpl`
  answers them; the trait defaults fail loudly.
- A merged CRM company's old id lives in `crm_company_aliases`, a merged
  contact's in `crm_contact_aliases`. Access checks are for exactly the id they
  are given and never follow it. A boundary that accepts old ids calls
  `EntityAccessService::current_entity_id` (or the batched
  `merged_crm_company_ids` / `merged_crm_contact_ids`) first, then authorizes,
  reads and writes the returned id, so a receipt can't authorize one record
  while the write names another. A wrapper service (`ViewOnlyAccess`) must
  delegate both lookups: their defaults answer that nothing was merged.
- Source and grant lookups used by live activity checks have a local 15-second statement timeout. Keep team-bot company/contact lookups fenced by record ID before filtering team ownership; stale statistics otherwise favor team-wide scans.
- Keep fresh pipeline channel-source lookups parameterized through the fenced viewer row; stale statistics can otherwise choose a scan of all channel memberships.
- `OutsideTeamPeopleLookup::get_outside_team_people` (`queries/outside_team_people.rs`) lists, for an `EntityAccessReceipt<EditAccessLevel>` on a document (the web app asks for tasks) or project (initiative), up to `MAX_OUTSIDE_TEAM_PEOPLE` (50) people outside the viewer's team who can open it: users named in its grants (newest first), then active members of the channels it is shared into that the viewer belongs to. Agents, deactivated accounts and the viewer's team are left out; a viewer without a team sees everyone. Named grants (200), channels (20) and members per channel (1,000) are capped separately so one source cannot crowd out the other, and before the team and account checks, so on a very widely shared item an outside person can miss the list. Read-only, 5 s `statement_timeout`. The web app's assignee pickers are its only caller.
- `EntityShareProvenanceLookup::get_entities_share_provenance` (`queries/share_provenance.rs`) ranks how up to `MAX_SHARE_PROVENANCE_ENTITIES` (200) entities reached one viewer in one statement (`share_provenance/grants.sql`). It probes each requested entity's grants through `entity_access`'s entity index in a fenced lateral (joined plainly, stale statistics hash every grant the viewer holds), drops other sources with a hashed subplan (`= ANY($3)` makes a generic plan compare each grant with every source), resolves and ranks only the sources those grants came through, once each, into two `jsonb` lookups (not the viewer's every channel, and not once per grant), and keeps each entity's best rank. Read-only, 5 s `statement_timeout`. Precedence: `Direct > Dm > Channel > Team`, then named, then name (byte order), then lowest id.
