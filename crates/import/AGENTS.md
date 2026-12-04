# import

## What it is

The import ledger behind AI chat and Settings imports. Notion, Linear, Jira,
Asana, ClickUp, HubSpot, Attio and Slack items are staged, reviewed and copied
into Macro entities. An `ImportEntity` row moves `staged` → `importing` →
`imported` (or `discarded`); a workspace import also keeps an `import_run` row.

## Start here

- `src/domain/models.rs`: `ImportEntity`, `ImportSource` and the state machine.
- `src/domain/service/workspace.rs` (+ `run`, `events`): leases, adoption,
  reviews and the `Importer` plan/write contract every workspace import shares.
- `src/domain/service/notion_workspace.rs`, `tracker_workspace.rs`,
  `crm_workspace.rs`: planning and writing per source family.
- `src/inbound/toolset.rs`, `src/inbound/axum_router.rs`: chat tools, `/import/*`.
- `src/outbound/pg_import_repo.rs`: ledger and run SQL.

## Scope

- Owns: the ledger, reviewed workspace imports, Slack discovery and admission.
- Not here: live links to external items → `crates/foreign_entity`; source API
  readers → `crates/import_<source>`; CRM records → `crates/crm`.

## Boundaries

- Depends on: `agent_session` (review events), `connectors`, `import_notion`,
  `import_tracker`, `models_databases`, `properties`.
- Used by: `ai_tools` (`build_import_repo`, the writers), `slack_integration`,
  `services/agent_harness_service` (routes, the run sweeper).

## Recipes

- Add a source: `src/outbound/<source>.rs` → `src/source_binding.rs` →
  `src/domain/service.rs`, with a flag in `ImportSource::rollout_flag`.

## Checks

- `cargo test -p import`

## Gotchas

- A workspace import writes only through its review: `start_reviewed_write` and
  `approve_reviewed_write` commit the review fence, sharing and claimed rows in
  one transaction. The generic accept/finalize paths reject plan rows.
- Jobs run detached under a `RunLease` (owner, `adoptions`, review). A lapsed
  lease is adopted by the next report read or the harness sweeper; a fenced
  write that no longer matches all three stops as `LeaseLost`. The stale-row
  reapers skip workspace imports for this reason.
- Ids are deterministic so a resumed write reuses what it made: UUIDv5 from the
  ledger generation, and `UUIDv5(team, "<source>:<key>")` for CRM create
  requests, pinned in `src/domain/ports/test.rs`. Changing either strands copies.
- `team_id` on a row means "the team's copy": only shared objects claim it,
  under the `import_entity_*_team_object_key` unique indexes. Personal copies
  never take it; a teammate links the finished team copy instead.
- Personal items are created with link sharing off and filed through
  `personal_item_folder` (`notion_workspace/personal.rs`), which moves them out
  of folders with explicit grants. Derive visibility once with
  `ImportVisibility::from_shared`; share a folder only when all of it is shared.
- Rollout order: a build without `known_source`/`managed_sources` fails on a
  new source's rows, and older workers reject new `WrittenKind`s. Ship readers
  first; turn a source's flag on only once the rollback baseline reads it.
- Stored names: never rename a `CrmLoss` or `WrittenKind` variant. Reports carry
  `failure_text` from the `RunErrorKind`, never a provider's raw error.
- CRM writes are bound to the team the plan was staged for (`CrmMeta::team`)
  and try a written marker, CRM's request receipt, then a natural key before
  creating. A deleted or hidden record fails as `CrmRecordUnavailable`.
- A cancel settles in one transaction locking the run, then waiters, then the
  review's rows; new statements keep that lock order.
- Keep `NotionPlanRepo::dependency_ids`' literal predicates aligned with
  `import_entity_notion_review_sources_idx`, or it scans the user's ledger.
- Hosts register each reader (`with_notion_connections`,
  `with_tracker_connections`, `with_clickup`, `with_hubspot`, `with_attio`,
  `with_crm_writer`); a missing one answers "not connected" or "not available".
- Source MCP tools come from `service::source_tools` with the connectors
  handle, never a slug or server URL of this crate's own.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Skill:
  `cloud-storage-hexagonal-architecture`
- Docs: `docs/runbooks/slack-archive-import.md`,
  `docs/runbooks/slack-live-channel-import.md`, `crates/crm/AGENTS.md`
