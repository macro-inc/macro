---
name: pattern-importer
description: "How data is imported from another product (Notion, Linear, Jira, Asana, ClickUp, HubSpot, Attio, Slack) here — a read-only import_<vendor> crate that turns the vendor's API into a typed inventory, and the shared import crate's reviewed run that plans, asks the owner, and writes Macro entities through a ledger that survives crashes, retries and teammates. Load before adding an import source, changing what a source reads or writes, or touching the import ledger, review, lease or rollout of an import."
---

# Importer pattern

An import copies a workspace into Macro once, under the owner's review. It is
not a live link (`foreign_entity`) and not a continuous sync (`granola_sync`,
`database_syncs`).

It has two halves:
- **`import_<vendor>`** reads only. It turns the vendor's API into a typed,
  source-neutral inventory behind a read port. It reaches the vendor only
  through the user's connection in `connectors`
  ([pattern-connected-accounts](../pattern-connected-accounts/SKILL.md)) and
  the shared transport in `import_tracker`.
- **`import`** owns everything else: the ledger (`import_entity`), the run
  (`import_run`), planning, the review card, approval, the lease, the write
  into Macro entities, the report and the AI tools.

A new source supplies an inventory and its ledger keys; it never re-implements
the run. Mechanics and every invariant are in
[`import`'s AGENTS.md](../../../crates/importers/import/AGENTS.md).

## Role model

`crates/importers/import_attio`, with its half in `import`
(`core/src/service/attio_workspace.rs` + `plan.rs`,
`core/src/toolset/import_from_attio.rs`). It is the newest source and the
cleanest:
- `domain.rs`: a typed inventory, a typed `AttioError` and the
  `AttioConnections` port.
- `outbound/client.rs`: `AttioRead`, the closed set of requests, so no caller
  can pass a path or body.
- `client/wire.rs`: every answer shape, each citing its reference page, with
  fixtures built from the vendor's OpenAPI document, not captures.
- Paging that survives records created mid-read.
- `standin.rs`: a synthetic vendor other crates' tests answer through
  `FakeConnectors`.
- A rollout flag and a `StagingCheck` that refuses a plan whose connection
  changed account.

Anti-examples:
- `import_notion` predates the shared transport (its own `reqwest` error
  classification). Its single-page `ImportNotionPage` path still carries raw
  provider text into results.
- `import_hubspot` has no rollout flag and no staging check.

## How we do it

- **Read crate.** `import_<vendor>` with `domain` (inventory, error, port)
  and `outbound/client` (closed request enum, `wire.rs`, fixtures,
  `test.rs`). Read through `connectors::ApiConnectionsService` and
  `import_tracker::outbound::connection`. Declare a provider's own
  rate-limit headers and refusal shape on `Connections`, never in the shared
  transport. How the HTTP client itself is written:
  [pattern-external-provider](../pattern-external-provider/SKILL.md).
- **Source.** An `ImportSource` variant. `rollout_flag` has no default, so
  decide it. Convert the inventory into the neutral shape (`CrmInventory`, or
  the tracker inventory) in `import/core/src/service/<vendor>_workspace/plan.rs`.
  Register the reader on the host with `with_<vendor>`.
- **Ledger keys.** Stable, globally unique keys
  (`{workspace}:{object}:{record}`), plus a team unique index built
  `CONCURRENTLY` and validated in a later migration
  ([pattern-sqlx](../pattern-sqlx/SKILL.md), `migration-review`). Never
  rename a key format, a stored loss name or a derivation: receipts and
  UUIDv5 ids hang off them.
- **Write.** Through the host's `WorkspaceWriter`/`CrmImportWriter`, with
  deterministic ids from the ledger row, so a replay after a lost response
  reuses the same entity. Visibility comes from the reviewed verdict
  (`ImportVisibility::from_shared`), never from independent flags.
- **Run.** Planning and writing run detached on the host's `TaskTracker`,
  hold a lease on the run row, and are adopted by another process when the
  lease lapses ([pattern-background-jobs](../pattern-background-jobs/SKILL.md)).
- **Errors.** Typed (`RunErrorKind`, `ForbiddenReason`). Reports and agent
  answers are written from the kind. The provider's text is only logged,
  since it can name people.
- **Surfaces.** An `ImportFrom<Vendor>` tool
  ([pattern-ai-tool](../pattern-ai-tool/SKILL.md)) and a web catalog row in
  `features/connector-import` whose `ImportProvider.flag` uses the same key.

## Rules

- [pattern-hex](../pattern-hex/SKILL.md): vendor crates are outbound
  adapters behind `import`'s ports. They never write to Macro or to the
  vendor.
- [Observability](../../rules/observability.md): spans per phase (inventory,
  plan, write object) with run, source and object ids. Never titles, error
  text or payloads.
- CS-72 in [`rust/security.md`](../../rules/rust/security.md): credentials
  stay in `connectors`.

## Gotchas

- Builds from before a source can't read its rows. Readers skip unknown
  sources (`known_source`), but keep a new source's flag off until no build
  without those tolerant readers is the rollback baseline.
- Rows a teammate's import already holds are linked, not copied
  (`import_entity_team_object_key`, `claim_team_object`). A personal copy
  never takes `team_id`.
- Inventory reads must be complete. Reject repeating cursors; never truncate
  a workspace silently.
- Imported items keep their source dates (`SourceDates`) so old pages stay
  out of Home.

## Test

Client: fixture tests per read, paging, 401/403/429 and a workspace that
changes mid-read (`cargo test -p 'import_<vendor>_*'`). Plan and write:
`cargo test -p 'import_*'` (`SQLX_OFFLINE` unset) against the stand-in, covering
replay after a crash, adoption, a teammate's claim and a changed connection
([pattern-testing](../pattern-testing/SKILL.md)). Before the flag goes on,
prove the source once against a real workspace on dev, never prod.
