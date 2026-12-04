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
source: enriched
---

# fix(crm): let pipeline editors share pipelines with people

[#8075](https://github.com/macro-inc/macro/pull/8075), merged 2026-10-15.

## Symptom

Pipeline editors, including private owners and team editors, could not share pipelines with people or channels.

## Root cause

The share dialog did not allow pipeline forwarding, and the pipeline API lacked the channel grant update path.

## Fix

`pipeline-adapter.tsx` uses the pipeline share identity and `queries/pipeline-sharing.ts` sends channel grant updates. Editors can manage recipient access, team-level changes remain owner-only, and viewers can copy the link.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx` and `crates/crm/tests/pipelines.rs` cover the sharing flow and permissions.

## Prior art

None found.
