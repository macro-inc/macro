---
pr: 8075
title: "fix(crm): let pipeline editors share pipelines with people"
date: 2026-10-15
area: "crm"
crates:
  - "complete_graph"
  - "crm"
  - "document_storage_service"
  - "sdk"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/queries/pipeline-sharing.ts"
  - "apps/web/src/features/crm/sharing-adapter.ts"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/complete_graph/Cargo.toml"
  - "crates/complete_graph/src/schema/test/crm_record.rs"
  - "crates/crm/Cargo.toml"
  - "crates/crm/src/domain/pipelines.rs"
  - "crates/crm/src/inbound/pipelines.rs"
  - "crates/crm/src/outbound/pipelines.rs"
  - "crates/crm/tests/pipelines.rs"
  - "docs/AGENT_GUIDE/databases.md"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/document_storage_service/src/api/swagger.rs"
severity: user-facing
source: backfilled
---

# fix(crm): let pipeline editors share pipelines with people

[#8075](https://github.com/macro-inc/macro/pull/8075), merged 2026-10-15.

## Symptom

- **Owner of a private pipeline couldn't share it.** The share dialog hard-coded `crm_pipeline` to the "Only the owner can change team access" notice (`canForward` was always false for pipelines), so even the owner got no people/channel picker.
- **Team pipelines could only be shared by their creator.** Sharing was team-access only, and that required owner access. Team members (who have edit access) had no way to share.
- **No way to share a pipeline with a person.** Pipelines had no channel-grant endpoint. Sending a pipeline in a message grants nothing, and a `crm_pipeline` attachment rendered as a document preview.

## Root cause

_not recorded_

## Fix

Pipelines now share the way documents do:

- **Anyone who can edit a pipeline shares it.** That includes every member of a team pipeline. Editors pick people or channels plus an access level, then change or remove that access in **People**.
- **Team access stays owner-only.** This matches documents, where `authorize_team_share` requires the owner. A teammate can't make a team pipeline private and lock everyone else out.
- **Viewers can only copy the link.** They see "Only editors can share this pipeline."
- **Shared teammates see the pipeline in their CRM sidebar.** `GET /crm/pipelines` already resolves channel grants (`list_pipeline_access` matches channel source ids), so a DM grant is enough.

Backend (`crates/crm`):
- Added `GET`/`PATCH /crm/pipelines/{id}/permissions` (`SharePermissionV2` / `UpdateSharePermissionRequestV2`). Both take an **edit** receipt and are channel grants only. Link and team changes there are refused, and so are duplicate channels, owner level, and more than 100 grants. Same validation as database sharing.
- The repo writes grants through `entity_access_db_utils::update_entity_access_channel_share_permissions` under the existing `lock_live` row lock. Sharing serializes with trash, and there are no new SQLx queries or `.sqlx` files.
- `PUT /sharing` (team access) is unchanged and still owner-only. So is the `EditPipeline` AI tool.

Frontend:
- `ShareModal` lets pipeline editors forward and manage recipients through `recipientPermissions()`. Team controls still use the real permission.
- Forwarding a pipeline grants the destination **before** sending, through `prepareChannel`, as native projects already do, because sending doesn't grant pipelines. The message carries a `crm_pipeline` attachment (`blockAlias: 'pipeline'`).
- `stringToItemType` accepts `crm_pipeline`, so pipeline attachments preview through `fetchCrmPipelinePreviews` and open the pipeline block.
- Editors read the full recipient list. Viewers get the owner-only roster built from the pipeline itself.

Also:
- Regenerated the storage OpenAPI spec, web zod types and SDK.
- The two new SDK endpoints are listed in `storageBacklog` next to every other unwrapped pipeline endpoint ("CRM pipelines fit the crm namespace but are not wrapped yet").
- Updated `docs/AGENT_GUIDE/{databases,surfaces}.md`.

## How it was found

_not recorded_

## Prevention

- `cargo test -p crm` against a private Postgres: all suites pass. New `editors_share_with_people_and_only_the_owner_changes_team_access` covers:
  - The owner shares a private pipeline in a DM, and the teammate's `list` shows it at the granted level.
  - That editor reshares it, and can't get an owner receipt.
  - The resulting viewer can't share.
  - Invalid requests are refused.
  - Removing the grants removes it from their list.
  - Every team member can share a team pipeline.
  - A trashed pipeline can't be shared.

  The HTTP test covers the new routes (outsider 401, link change 400, owner 200).
- `cargo test -p complete_graph`: unit tests pass. Its doctests fail on missing crates unrelated to this change.
- `ShareButton.test.tsx`:
  - The owner's forward grants before sending and attaches `crm_pipeline`.
  - An editor can share and remove a recipient but sees no team control (desktop + mobile).
  - A viewer only copies the link.
- `itemType.test.ts`, ForwardToChannel and CRM vitest suites, `tsc`, `just check`, SDK `check` + `coverage`.

**Browser (local headless stack, `team-perms` seed, team Acme with CRM enabled):**
- **Alice, owner of a private pipeline:** Share opens the people picker, the People list and Team access, with no "only the owner" notice. She shared it with Carol (a plain member) at **Edit**:
  - The network order was `PATCH …/permissions` then `POST /messages`.
  - The DB shows an `edit` grant on the Alice–Carol DM.
  - The message carries a `crm_pipeline` attachment.
- **Carol:**
  - Her Customers sidebar lists the private "Hutch share test" pipeline.
  - On the team pipeline she gets the people picker but no Team access control.
  - The DM attachment shows the pipeline icon and name, and opens the pipeline.
- **Carol (editor through the DM) reshared it with Erin at View:**
  - Erin's sidebar lists it.
  - Her Share dialog shows only "Only editors can share this pipeline." and Copy Link.

## Prior art

_not recorded_
