# entity_access

Read checks proven by `EntityAccessReceipt`; check callers before
changing signatures. Grant writes: `entity_access_management`; raw queries: `entity_access_db_utils`.
Layers: core, inbound, outbound

## Recipes
- New entity kind: `AccessRepository` method (one `get_<entity>_access` per kind) →
  `core/src/service.rs` → `outbound/src/pg_access_repo.rs`. If its users are exactly
  its `entity_access` grants, list it in `GRANT_AUDIENCE_KINDS` for bulk lookups.
- Debug: `cargo run -p entity_access_outbound --bin explain_access --features explain_binary`.

## Checks

- `cargo test -p 'entity_access_[cio]*'` (`SQLX_OFFLINE` unset, `just setup_macrodb`)

## Gotchas
- Downstream code takes an `EntityAccessReceipt<R>`, never a raw boolean or level.
- Event routines check only `generate_relationship_access_receipt`.
- Batch checks must match single-entity checks per id; change both SQL paths and
  extend the comparison test (documents
  `pg_access_repo/test/documents_access.rs`, threads
  `queries/thread_access/test/batch.rs`, CRM imports `test/import_access.rs`).
- Authorize and lock writes outside read-only `resolve_task_access_scope`.
- A failed chunk of a batched thread check marks only its own threads failed
  (`Unavailable`/`Internal`); never answer them from the statements that ran.
- Omit user ids from spans; use `user_source_ids` for `source_id_count`.
- `get_user_source_ids` and channel rosters are cached ~10 s per process; callers reacting
  to their own access change read uncached `get_current_*`. Route new errors
  through `anyhow_access_error` (it handles `Arc<sqlx::Error>`).
- `EntityAccessServiceImpl::for_one_query` shares reads within one request only.
- CRM receipts and audiences need current `team_user.crm_access` or an admin/owner role;
  CRM denial removes only team grants.
- Access checks never follow merged CRM ids (`crm_company_aliases`/`crm_contact_aliases`):
  call `current_entity_id` before authorization and writes; wrappers delegate both lookups.
  Old-id activity rows go through `visible_crm_history`.
- Fence grant checks by attachment thread or parent document and shared/fresh
  channel-source lookups by viewer row; preserve fences and timeouts for team-bot
  CRM, pipeline, and `queries/share_provenance/` lookups against stale statistics.
- Signed `agent_id` attribution becomes a bot receipt only for new message posts; reads,
  edits, deletes and reactions keep the caller identity.
- Resolve Soup call viewers via `get_call_list_viewers` + `CallListReach` (direct
  grants for standalone calls; direct/channel/team for channel and imported calls).
- `OutsideTeamPeopleLookup` requires a document/project edit receipt and lists
  up to 50 outside people. Keep caps (200 named grants, 20 shared channels,
  1,000 members/channel), account/team exclusions, read-only transaction and 5 s
  timeout; apply caps before exclusions.

Rules: `.agents/rules/rust/security.md`; skill: `cloud-storage-hexagonal-architecture`.
