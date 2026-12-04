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
- Every batched check must answer each id exactly as its single-entity check does; change
  their SQL together and extend the comparison test (documents
  `pg_access_repo/test/documents_access.rs`, threads
  `queries/thread_access/test/batch.rs`, CRM imports `test/import_access.rs`).
- A failed chunk of a batched thread check marks only its own threads failed
  (`Unavailable`/`Internal`); never answer them from the statements that ran.
- Spans never record a user id; new checks that fetch source ids go through
  `user_source_ids` so spans get `source_id_count`.
- `get_user_source_ids` and channel rosters are cached ~10 s per process; callers reacting
  to their own access change read uncached `get_current_*`. Route new errors
  through `anyhow_access_error` (it handles `Arc<sqlx::Error>`).
- `EntityAccessServiceImpl::for_one_query` shares reads within one request only.
- CRM receipts and audiences need current `team_user.crm_access` or an admin/owner role;
  CRM denial removes only team grants.
- Access checks never follow merged CRM ids (`crm_company_aliases`/`crm_contact_aliases`):
  boundaries call `current_entity_id` first, then authorize and write the returned id. A
  wrapper service must delegate both merge lookups. Activity keeps rows under old ids, so
  its readers call `visible_crm_history`: it resolves the batch (`merged_crm_entity_ids`)
  and checks only the records the ids name now.
- Several lookups are fenced by record id or viewer row against stale statistics
  (team-bot CRM lookups, pipeline channel sources, `queries/share_provenance/`); keep the
  fences and their statement timeouts.
- Signed `agent_id` attribution becomes a bot receipt only for new message posts; reads,
  edits, deletes and reactions keep the caller identity.
- Resolve Soup call viewers via `get_call_list_viewers` + `CallListReach` (direct
  grants for standalone calls; direct/channel/team for channel and imported calls).
- `OutsideTeamPeopleLookup` takes an edit receipt for a document or project and
  lists up to 50 outside people. Preserve its separate caps (200 named grants,
  20 shared channels, 1,000 members per channel), account/team exclusions,
  read-only transaction and 5 s timeout; caps apply before exclusions.

Rules: `.agents/rules/rust/security.md`; skill: `cloud-storage-hexagonal-architecture`.
