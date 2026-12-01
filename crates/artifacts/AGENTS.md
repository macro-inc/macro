# artifacts

## What it is

Artifacts: HTML pages an agent writes and saves as Macro documents (file type
`artifact`). This crate owns their immutable versions, their files, the
content token and the content domain that serves each page from an origin of
its own inside Macro's frame document. Hosted by
`services/document_storage_service`; the web block is
`apps/web/src/features/block-artifact`. Architecture:
[docs/architecture/artifacts.md](../../docs/architecture/artifacts.md).

## Start here

- `src/domain/service.rs`: the use cases (`ArtifactsApi` in `domain/api.rs`).
- `src/domain/manifest.rs`: what a version may hold, and the declarations
  refused until their phase lands.
- `src/domain/token.rs`: the content token (one version, one viewer, minutes).
- `src/domain/policy.rs` + `src/domain/origins.rs`: the content domain's
  headers, hosts and the runtime injection.
- `src/domain/assets/`: Macro's own code on the content domain: the runtime
  stub (`runtime-<n>.js`) and the frame document.
- `src/inbound/content_router.rs`: every request on a content host.

## Scope

- Owns: `artifact_versions`, files under `artifacts/<document_id>/` in the
  document bucket, `/artifacts` routes, the content domain.
- Not here: the artifact document, its sharing and its creation activity →
  `crates/documents` (`DocumentCreator::create_artifact`, the link-share gate
  in `edit_document`); channel grants → `crates/channels`
  (`reference_sharing.rs`).

## Boundaries

- Depends on: `entity_access` receipts, `model_owner::CreationPrincipal`,
  `feature_flags` (`enable-artifacts`).
- Used by: `services/document_storage_service` (its only host; its
  `outbound/artifacts.rs` adapts the documents domain to `ArtifactDocuments`).

## Recipes

- A new runtime contract: a `RuntimeVersion` variant →
  `domain/assets/runtime-<n>.js` → `assets::runtime_script`; never change a
  shipped contract's script in a way old pages would notice.
- Accept a declaration a later phase enforces: lift its line in
  `manifest::validate_declares` together with the code that enforces it.

## Checks

- `cargo test -p artifacts --features inbound,outbound` (`DATABASE_URL` set,
  `SQLX_OFFLINE` unset).

## Gotchas

- Content hosts reach only the content router: DSS dispatches by host before
  CORS, auth and routing. Never mount another route that could answer on them.
- Never serve an artifact's bytes as a page from an API origin; the files
  route returns JSON.
- The frame script's sandbox string must equal `PAGE_SANDBOX`; a test holds it.
- Never record a content token: spans carry the viewer hash.
