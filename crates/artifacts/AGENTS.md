# artifacts

## What it is

Artifacts: HTML pages an agent writes and saves as Macro documents (file type
`artifact`). This crate owns their immutable versions, their files, the
content token and the content domain that serves each page from an origin of
its own inside Macro's frame document; its own database (row changes at "Can
use"); and public links (the visitor's view, the team switch, reports). Hosted
by
`services/document_storage_service`; the web block is
`apps/web/src/features/block-artifact`. Architecture:
[docs/architecture/artifacts.md](../../docs/architecture/artifacts.md).

## Start here

- `src/domain/service.rs`: the use cases (`ArtifactsApi` in `domain/api.rs`);
  `service/database.rs` chooses and writes an artifact's own database,
  `service/public.rs` serves public links, reports and the team switch.
- `src/domain/manifest.rs`: what a version may hold, and the declarations
  refused until their phase lands.
- `src/domain/token.rs`: the content token (one version, one viewer, minutes).
- `src/domain/policy.rs` + `src/domain/origins.rs`: the content domain's
  headers, hosts and the runtime injection.
- `src/domain/assets/`: Macro's own code on the content domain: the runtime
  stub (`runtime-<n>.js`) and the frame document.
- `src/inbound/content_router.rs`: every request on a content host.
- `src/domain/shared_reads/`: shared reads (declared, approved by the
  recorded owner, served from stored answers, refreshed as the approver);
  `src/outbound/pg_shared_reads.rs`, `src/inbound/shared_reads_router.rs` and,
  behind the `consumer` feature, `src/inbound/database_events.rs` (the
  `macro.databases` consumer and the refresher).

## Scope

- Owns: `artifact_versions`, `artifacts`, `team_artifact_settings`,
  `artifact_reports`, `artifact_grants`, `artifact_shared_results`, files
  under `artifacts/<document_id>/` in the document bucket, `/artifacts`
  routes, the content domain, the `artifact-shared-reads` consumer group.
- Not here: the artifact document, its sharing and its creation activity →
  `crates/documents` (`DocumentCreator::create_artifact`, the link-share gate
  in `edit_document`, which reads `team_artifact_settings`); channel grants →
  `crates/channels` (`reference_sharing.rs`); derived access to the
  artifact's database → `crates/entity_access` and Soup; row-only writes →
  `crates/databases` (`DatabaseRowWrites`).

## Boundaries

- Depends on: `entity_access` receipts, `model_owner::CreationPrincipal`,
  `feature_flags` (`enable-artifacts`), `databases` ports (its own database,
  through `outbound/service_databases.rs`), `rate_limit` (database writes per
  viewer, public routes per address); with `consumer`, `kafka_util` and
  `macro_event_broker`.
- Used by: `services/document_storage_service` (its only host; its
  `outbound/artifacts.rs` adapts the documents domain to `ArtifactDocuments`).

## Recipes

- A new runtime contract: a `RuntimeVersion` variant →
  `domain/assets/runtime-<n>.js` → `assets::runtime_script`; never change a
  shipped contract's script in a way old pages would notice.
- Accept a declaration a later phase enforces: lift its line in
  `manifest::validate_declares` together with the code that enforces it.
- A new route a public visitor reaches: no credential, a per-address limit,
  and a service method that checks the link still serves
  (`serving_document`).

## Checks

- `cargo test -p artifacts --features inbound,outbound,consumer` (`DATABASE_URL`
  set, `SQLX_OFFLINE` unset).

## Gotchas

- Content hosts reach only the content router: DSS dispatches by host before
  CORS, auth and routing. Never mount another route that could answer on them.
- Never serve an artifact's bytes as a page from an API origin; the files
  route returns JSON.
- The frame script's sandbox string must equal `PAGE_SANDBOX`; a test holds it.
- Never record a content token: spans carry the viewer hash.
- An artifact's database is chosen once. Never let a version move it to
  another database; `attach_database` only fills an empty slot.
- A visitor never gets an old version or a person's token: `visitor_view`
  always issues `Viewer::Visitor` for the current version.
- Shared reads never run a query for a reader: serving reads the stored
  answer only. Never record an answer's rows in a span.
- Approving, revoking and refreshing are person-only (`is_program_run`) and
  need the recorded owner, not an Owner grant: an Owner receipt can come from
  a share or a folder.
