# artifacts

## What it is

Artifacts: HTML pages an agent writes and saves as Macro documents (file type
`artifact`). This crate owns their immutable versions, their files, the
content token and the content domain that serves each page from an origin of
its own inside Macro's frame document; the runtime's server side (a page's
credential, viewer consent, rail pins and the person's Home widgets); its own database (row changes at
"Can use"); shared reads; and public links (the visitor's view, the team
switch, reports); and refreshes (a page asking a routine its owner approved
to run now); remix (a new artifact from another's current version), the
team gallery, and previews (a picture of each artifact's page for its card). Hosted by `services/document_storage_service`; the web
block is
`apps/web/src/features/block-artifact`. Architecture:
[docs/architecture/artifacts.md](../../docs/architecture/artifacts.md).

## Start here

- `src/domain/service.rs`: the use cases (`ArtifactsApi` in `domain/api.rs`);
  `service/database.rs` chooses and writes an artifact's own database,
  `service/public.rs` serves public links, reports and the team switch,
  `service/remix.rs` remixes.
- `src/domain/preview/`: previews, rendered by the AI editing worker's
  headless browser as the owner and held by the web app's render host to
  the page's own database and shared reads; `outbound/pg_records/previews.rs`
  (the queue in `artifacts`), `outbound/s3_objects.rs` (images),
  `inbound/preview_router.rs`, `inbound/preview_renderer.rs` (the loop).
  DSS implements `PreviewRenderer` (`outbound/artifact_previews.rs`).
- `src/domain/gallery/`: the team gallery (listing, which shares with the
  owner's team, and the team's list); `src/outbound/pg_records/gallery.rs`,
  `src/inbound/gallery_router.rs`. DSS implements `GalleryShares` over the
  documents domain.
- `src/domain/manifest.rs`: what a version may hold, and the declarations
  refused until their phase lands (model calls).
- `src/domain/token.rs`: the content token (one version, one viewer, minutes).
- `src/domain/policy.rs` + `src/domain/origins.rs`: the content domain's
  headers, hosts and the runtime injection.
- `src/domain/assets/`: Macro's own code on the content domain: the runtime
  stub (`runtime-1.js`; runtime 2 is `code_mode_assets::ARTIFACT_RUNTIME`,
  built from `packages/code-mode-sdk/src/artifact-runtime.ts`), the frame
  document, which stamps each page message with the person's gesture, and
  Macro's stylesheet for pages (`styles-1.css`, with its font).
- `src/inbound/content_router.rs`: every request on a content host.
- `src/domain/runtime_service.rs` (`ArtifactRuntimeApi` in
  `runtime_api.rs`, ports in `runtime_ports.rs`): the page credential,
  consent, rail pins and Home widgets; `src/inbound/runtime_router.rs` their
  routes, `src/outbound/pg_runtime.rs` their tables.
- `src/domain/shared_reads/`: shared reads (declared, approved by the
  recorded owner, served from stored answers, refreshed as the approver);
  `src/outbound/pg_shared_reads.rs`, `src/inbound/shared_reads_router.rs` and,
  behind the `consumer` feature, `src/inbound/database_events.rs` (the
  `macro.databases` consumer and the refresher).
- `src/domain/refresh/`: refreshes (declared, approved by the recorded owner
  for a routine they own, pinned to its revision, run as the approver past
  the gap); `src/outbound/pg_routine_grants.rs`, `src/inbound/refresh_router.rs`.
  DSS implements `OwnerRoutines` over the scheduled-action service.

## Scope

- Owns: `artifact_versions`, `artifacts`, `team_artifact_settings`,
  `artifact_reports`, `artifact_grants`, `artifact_shared_results`,
  `artifact_viewer_consents`, `artifact_rail_pins`,
  `artifact_home_widgets`, files and preview
  images under `artifacts/<document_id>/` in the document bucket, `/artifacts` routes, the
  content domain, the `artifact-shared-reads` consumer group.
- Not here: performing a page's requests → the web app's
  `features/block-artifact/bridge`; signing credentials → the authentication
  service (`AuthServiceClient::issue_artifact_credential`); the artifact
  document, its sharing and its creation activity → `crates/documents`
  (`DocumentCreator::create_artifact`, the link-share gate in
  `edit_document`, which reads `team_artifact_settings`); channel grants →
  `crates/channels` (`reference_sharing.rs`, which reads live
  `artifact_grants`); derived access to the artifact's database →
  `crates/entity_access` and Soup; row-only writes → `crates/databases`
  (`DatabaseRowWrites`).

## Boundaries

- Depends on: `entity_access` receipts, `model_owner::CreationPrincipal`,
  `feature_flags` (`enable-artifacts`; on for everyone in local stacks), `databases` ports (its own database,
  through `outbound/service_databases.rs`), `rate_limit` (credentials and
  database writes per artifact and viewer, public routes per address),
  `code_mode_assets` (runtime 2); with `consumer`, `kafka_util` and
  `macro_event_broker`.
- Used by: `services/document_storage_service` (its only host; its
  `outbound/artifacts.rs` adapts the documents domain to `ArtifactDocuments`).

## Recipes

- A new runtime contract: a `RuntimeVersion` variant →
  `domain/assets/runtime-<n>.js` (or a generated bundle) →
  `assets::runtime_script`; never change a shipped contract's script in a way
  old pages would notice. Runtime 2 follows the SDK, which only adds.
- Change Macro's stylesheet: only add classes and tokens to `styles-1.css`;
  a change that would break a page linking it is a new `styles-<n>.css` in
  `assets::stylesheet`. Keep every rule inside Macro's cascade layers and no
  viewport heights (`assets/test.rs` holds both), and list new classes in the
  SDK's `artifacts` TSDoc. A rule that draws a category color reads
  `var(--series, …)`, which the series, status and priority classes set
  (`assets/test.rs` holds the existing ones); render a sample page in light,
  dark and at phone width before changing the look.
- Accept a declaration a later phase enforces: lift its line in
  `manifest::validate_declares` together with the code that enforces it.
- A new route a public visitor reaches: no credential, a per-address limit
  (`spend`, or `PublicLimiter` from a router without the limiter type), and
  either a service method that checks the link still serves
  (`serving_document`) or a check of the visitor's content token
  (`ContentTokens::verify_visitor`).

## Checks

- `cargo test -p artifacts --features inbound,outbound,consumer` (`DATABASE_URL`
  set, `SQLX_OFFLINE` unset).

## Gotchas

- Content hosts reach only the content router: DSS dispatches by host before
  CORS, auth and routing. Never mount another route that could answer on them.
- Never serve an artifact's bytes as a page from an API origin; the files
  route returns JSON.
- The frame script's sandbox string must equal `PAGE_SANDBOX`; a test holds it.
- Never let the frame document or the page allow full screen (`allow`,
  sandbox, Permissions-Policy): presenting is the app taking the element
  around its frame full screen on the person's click (docs, "Presenting").
- Never record a content token: spans carry the viewer hash. Never record or
  log a page credential (`IssuedCredential`'s `Debug` redacts it).
- Every runtime route refuses scoped credentials, internal callers and
  programs: a page must never get a credential, grant consent, pin itself or
  add itself to someone's Home. Keep `person_in_app` on any route added there.
- A Home widget settings save (`PATCH`) only updates a stored widget, never
  adds one: a late height save must not bring back a removed widget.
- A new POST read in `agent_correlation::scope::POST_READS` also goes in the
  web bridge's `post-reads.json`; `domain/assets/test.rs` fails otherwise.
- An artifact's database is chosen once. Never let a version move it to
  another database; `attach_database` only fills an empty slot.
- A visitor never gets an old version or a person's token: `visitor_view`
  always issues `Viewer::Visitor` for the current version.
- A preview shows the page's own database and shared reads, so it goes only
  to someone with the artifact's own view (`preview_router` refuses a
  visitor). The render runs any editor's page with the owner's credential:
  never let the render host relay a request that needs consent or an
  own-database read beyond `isViewerOwnRead`, and never log a
  `RenderRequest`'s frame URL or credential.
- Who gets their own view and who is a visitor is one rule,
  `runtime_service::page_level`: the credential route and `audience` (which
  `POST /view` and the public page use) both call it.
- Listing in the gallery shares the artifact with the owner's team: keep it
  person-only and for the recorded owner, record a share the listing made
  (`gallery_team_share`) before making it, and on unlisting remove only that
  share, only while it is still View.
- A remix copies files into its own prefix (`ArtifactObjects::copy`) and its
  database as structure only; never let it point at the original's bytes or
  rows, and remove its document and database when any step fails. Its shared
  reads of the original's database name copies of their saved queries over
  its own copy (`ArtifactDatabases::duplicate_queries`); never re-point a
  read of any other database.
- A refresh request passes the routine nothing and never runs it for a
  visitor; check `enabled` and the pinned revision before every run (a paused
  routine still runs by hand). Approving, revoking and the preview are
  person-only and need the recorded owner, as for shared reads.
- Shared reads and refreshes share `artifact_grants` and one live name space;
  their queries filter by `kind`.
- Shared reads never run a query for a reader: serving reads the stored
  answer only. Never record an answer's rows in a span. Every answer goes
  through `Answer::within_limit` before it is stored (`MAX_ANSWER_BYTES`).
- A public link holds shared rows on the server: while the public page
  serves, the refresher does not re-run a kept-up-to-date read unless its
  approval set `current_on_public_link` (`held_on_public_link`). Never move
  that rule into a client.
- Previewing, approving, revoking and refreshing are person-only
  (`person_only` in `shared_reads_router.rs`: the person's own session, and
  `is_program_run`), never an API key, SDK token or manager's credential; the last
  three also need the recorded owner, not an Owner grant: an Owner receipt can come from
  a share or a folder.
