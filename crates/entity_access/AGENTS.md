# entity_access

## What it is

Shared infrastructure for nearly every feature: read-side access checks for
any entity (documents, chats, projects, CRM, calls, threads and more), proven
by a typed `EntityAccessReceipt`. One of the most depended-on backend crates.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: `EntityAccessService` and
  `AccessRepository` (one `get_<entity>_access` per kind).
- `src/domain/models.rs`: `AccessLevel`, `RequiredPermission`,
  `EntityAccessReceipt`.
- `src/inbound/axum_extractors.rs`: extractors that resolve a receipt
  (feature `inbound`).
- `src/outbound/pg_access_repo.rs` + `src/outbound/pg_access_repo/queries/`:
  the Postgres adapter (feature `outbound`).
- `src/bin/explain_access.rs`: why a user has (or lacks) access.

## Scope

- Not here: writing or propagating grants → `crates/entity_access_management`;
  raw `entity_access` table queries → `crates/entity_access_db_utils`.

## Boundaries

- Used by nearly every domain crate and service that authorizes a request: a
  signature change ripples widely, so check callers first.

## Recipes

- New entity kind: `AccessRepository` method → `src/domain/service.rs` →
  `src/outbound/pg_access_repo.rs`. If its users are exactly its
  `entity_access` grants, list it in `GRANT_AUDIENCE_KINDS` for bulk lookups.
- Debug a grant: `cargo run -p entity_access --bin explain_access --features
  explain_binary`.

## Checks

- `cargo test -p entity_access` (`SQLX_OFFLINE` unset; local MacroDB via
  `just setup_macrodb`).

## Gotchas

- `#![deny(missing_docs)]`. Downstream code takes an
  `EntityAccessReceipt<R>`, never a raw boolean or level.
- Every batched check must answer each id exactly as its single-entity check
  does; change their SQL together and extend the comparison test:
  documents (`src/outbound/pg_access_repo/test/documents_access.rs`), threads
  (`src/outbound/pg_access_repo/queries/thread_access/test/batch.rs`), CRM
  imports (`src/outbound/pg_access_repo/test/import_access.rs`).
- A failed chunk of a batched thread check marks only its own threads failed
  (`Unavailable`/`Internal`); never answer them from the statements that ran.
- Spans never record a user id (a `MacroUserId` is an email). New checks that
  fetch source ids go through `user_source_ids` so spans get
  `source_id_count`.
- `get_user_source_ids` and channel rosters are cached ~10 s per process;
  callers reacting to their own access change use the uncached
  `get_current_*` reads (`tests/current_entity_users.rs`). Route new errors
  through `anyhow_access_error` (it handles `Arc<sqlx::Error>`).
- `EntityAccessServiceImpl::for_one_query` shares reads within one request;
  never keep it past that request.
- CRM receipts and audiences need current `team_user.crm_access` or an
  admin/owner role; CRM denial removes only team grants.
- Access checks never follow merged CRM ids
  (`crm_company_aliases`/`crm_contact_aliases`): boundaries call
  `current_entity_id` first, then authorize and write the returned id. A
  wrapper service must delegate both merge lookups.
- Several lookups are fenced by record id or viewer row against stale
  statistics (team-bot CRM lookups, pipeline channel sources, share
  provenance in `src/outbound/pg_access_repo/queries/share_provenance/`);
  keep the fences and their statement timeouts.
- Signed `agent_id` attribution becomes a bot receipt only for new message
  posts; reads, edits, deletes and reactions keep the caller identity.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
  · Skill: `cloud-storage-hexagonal-architecture`
