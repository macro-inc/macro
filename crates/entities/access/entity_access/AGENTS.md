# entity_access

Reads use `EntityAccessReceipt`; check callers before signature changes.
Use core/inbound/outbound layers, `entity_access_management` for grants,
and `entity_access_db_utils` for raw queries.

## Recipes
- New kind: `AccessRepository::get_<entity>_access` →
  `core/src/service.rs` → `outbound/src/pg_access_repo.rs`. If its users are exactly
  its `entity_access` grants, list it in `GRANT_AUDIENCE_KINDS` for bulk lookups.
- Debug: `cargo run -p entity_access_outbound --bin explain_access --features explain_binary`.

## Checks

- `cargo test -p 'entity_access_[cio]*'` (`SQLX_OFFLINE` unset, `just setup_macrodb`)

## Gotchas
- Downstream code takes an `EntityAccessReceipt<R>`, never a raw boolean or level.
- Event routines check only `generate_relationship_access_receipt`.
- Batch and single checks agree per id. Update both SQL paths and tests
  (`pg_access_repo/test/documents_access.rs`, `queries/thread_access/test/batch.rs`,
  `test/import_access.rs`).
- Authorize and lock writes outside read-only `resolve_task_access_scope`.
- A failed chunk of a batched thread check marks only its own threads failed
  (`Unavailable`/`Internal`); never answer them from the statements that ran.
- Omit user ids from spans; use `user_source_ids` for `source_id_count`.
- `get_user_source_ids` and channel rosters are cached ~10 s per process; callers reacting
  to their own access change read uncached `get_current_*`. Route new errors
  through `anyhow_access_error` (it handles `Arc<sqlx::Error>`).
- `EntityAccessServiceImpl::for_one_query` shares reads within one request only.
- CRM requires `team_user.crm_access` or admin/owner for team grants only.
  Single, batch and import checks enforce private ownership, including a
  contact's parent, with no role bypass.
- Resolve `current_entity_id` before auth and writes. Wrappers delegate both
  alias lookups. Feeds use `visible_crm_history`. Panels authorize the current
  id before `visible_crm_history_sources`. Retired ids grant nothing.
- Fence grant checks by attachment thread or parent document and shared/fresh
  channel-source lookups by viewer row; preserve fences and timeouts for team-bot
  CRM, pipeline, and `queries/share_provenance/` lookups against stale statistics.
- Signed `agent_id` attribution becomes a bot receipt only for new message posts; reads,
  edits, deletes and reactions keep the caller identity.
- Include live parent document or call grants in a single session's Soup audience.
- Resolve Soup call viewers via `get_call_list_viewers` + `CallListReach` (direct
  grants for standalone calls; direct/channel/team for channel and imported calls).
- `OutsideTeamPeopleLookup` needs document/project Edit and lists up to 50
  outsiders. Cap before exclusions: 200 grants, 20 channels, 1,000 members each.
  Keep account/team exclusions, a read-only transaction and 5 s timeout.

Rules: `.agents/rules/rust/security.md`; skill: `cloud-storage-hexagonal-architecture`.
