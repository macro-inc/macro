---
pr: 11320
title: "fix(email): show shared conversations in the thread roster"
date: 2026-11-18
area: "email"
crates:
  - "document_storage_service"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-41c11b1df0c02458f8c15ff96a8dd46d6fe68b25e77946fb0911cf65cff39066.json"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/queries/share/share-permissions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/threadChannelShare.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/threadChannelShareChannelName.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/tests/email-e2e/full-stack-sharing.spec.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/swagger.rs"
  - "services/document_storage_service/src/api/threads.rs"
  - "services/document_storage_service/src/api/threads/get_thread_channel_shares.rs"
  - "services/document_storage_service/src/outbound/entity_mutation.rs"
  - "services/document_storage_service/src/outbound/thread_channel_shares.sql"
  - "services/document_storage_service/src/service/entity_mutation.rs"
  - "services/document_storage_service/src/service/entity_mutation/project_contents/test.rs"
severity: user-facing
source: enriched
---

# fix(email): show shared conversations in the thread roster

[#11320](https://github.com/macro-inc/macro/pull/11320), merged 2026-11-18.

## Symptom

After granting email thread access through Share, the owner could not see or remove the grant in the reopened roster.

## Root cause

The roster did not load explicit thread channel grants, including the direct conversation created when sharing with a person.

## Fix

Load the owner's active channel grants with roster metadata through `share-permissions.ts`. Show them in `ShareButton.tsx` using the existing channel permission controls.

## How it was found

Repeated tests on both email providers failed at recipient visibility before the change.

## Prevention

`apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx` and the share roster regression cover grant display and removal.

## Prior art

None found.
