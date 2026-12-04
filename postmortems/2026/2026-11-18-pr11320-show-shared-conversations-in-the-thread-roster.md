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
source: backfilled
---

# fix(email): show shared conversations in the thread roster

[#11320](https://github.com/macro-inc/macro/pull/11320), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Sharing an email thread from the Share dialog gives the recipient access through the conversation, but reopening the dialog does not show that grant. The owner has no roster control to remove it.

The same roster regression ran 48 times per provider with retries disabled.
On `616f3d087b1`, all 96 attempts failed at recipient visibility. On
`3001aacd995`, all 96 passed, including grant removal and the recipient’s
subsequent denial.

## Fix

- Load the thread owner's explicit grants to channels where they are an active participant. The response supplies the metadata the roster needs for each listed channel.
- Show those grants in the existing Share roster, including the direct conversation created when sharing with a person. Use the existing channel permission controls to change or remove access.
- Exercise the share, roster, and removal through both email providers and document the roster behavior in the email agent guide.

The roster read lives on `EntityLifecycleService` beside the existing `update_thread_share_policy` write.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`
- `apps/web/tests/email-e2e/full-stack-sharing.spec.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`

## Prior art

_not recorded_
