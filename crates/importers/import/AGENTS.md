# import

The import ledger behind AI chat and Settings imports: Notion, Linear, Jira, Asana,
ClickUp, HubSpot, Attio and Slack items are staged, reviewed and copied into Macro. An
`ImportEntity` moves `staged` → `importing` → `imported` (or `discarded`); a workspace
import also keeps an `import_run`. Live links → `crates/entities/foreign_entity`; source readers
→ `crates/import_<source>`; CRM records → `crates/databases/crm`. Layers: `core`, `inbound`, `outbound`.

## Recipes

- Add a source: `outbound/src/<source>.rs` → `src/source_binding.rs` →
  `core/src/service.rs`, with a flag in `ImportSource::rollout_flag`.

## Checks

- `cargo test -p import_core -p import_inbound -p import_outbound`

## Gotchas

- A workspace import writes only through its review: `start_reviewed_write` and
  `approve_reviewed_write` commit the review fence, sharing and claimed rows in one
  transaction; the generic accept/finalize paths reject plan rows.
- Jobs run detached under a `RunLease` (owner, `adoptions`, review). The next report
  read or the harness sweeper adopts a lapsed lease; a fenced write that no longer
  matches all three stops as `LeaseLost`, so stale-row reapers skip workspace imports.
- Ids are deterministic so a resumed write reuses its copies: UUIDv5 from the ledger
  generation, `UUIDv5(team, "<source>:<key>")` for CRM requests (pinned in
  `core/src/ports/test.rs`). Changing either strands copies.
- `team_id` on a row means "the team's copy": only shared objects claim it, under the
  `import_entity_*_team_object_key` indexes; a teammate links the finished team copy.
- Personal items get link sharing off and are filed through `personal_item_folder`, out
  of folders with explicit grants. Derive visibility once with
  `ImportVisibility::from_shared`; share a folder only when all of it is shared.
- Rollout order: a build without `known_source`/`managed_sources` fails on a new
  source's rows, and older workers reject new `WrittenKind`s. Ship readers first; turn a
  source's flag on only once the rollback baseline reads it.
- Never rename a stored `CrmLoss` or `WrittenKind` variant. Reports carry
  `failure_text` from the `RunErrorKind`, never a provider's raw error.
- CRM writes are bound to the staged team (`CrmMeta::team`) and try a written marker,
  CRM's request receipt, then a natural key; a deleted or hidden record fails as
  `CrmRecordUnavailable`.
- A cancel locks the run, then waiters, then the review's rows, in one transaction;
  keep that lock order.
- Keep `NotionPlanRepo::dependency_ids`' literal predicates aligned with
  `import_entity_notion_review_sources_idx`, or it scans the user's ledger.
- Hosts register each reader (`with_notion_connections`, `with_crm_writer`, ...); a
  missing one answers "not connected". Source MCP tools come from `service::source_tools`.
- `check_rolled_out` also asks `SourceApiAccess` (`with_source_api_access`): a source
  whose app the connector catalog lists for MCP only is `SourceUnavailable`, never
  "connect it", since connecting would not give API access.

Runbooks: `docs/runbooks/slack-archive-import.md`,
`docs/runbooks/slack-live-channel-import.md`.
