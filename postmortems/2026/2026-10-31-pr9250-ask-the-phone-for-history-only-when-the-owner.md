---
pr: 9250
title: "fix(whatsapp): ask the phone for history only when the owner imports"
date: 2026-10-31
area: "whatsapp"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "document_storage_service"
  - "external_chat"
  - "sdk"
  - "sdk-docs"
  - "web"
  - "whatsapp_e2e"
  - "whatsapp_linked"
  - "whatsapp_session_service"
paths:
  - ".sqlx/query-16b84acaf9ea03605c0a85705d097ec3d2a4602c994c8014628dcba3be2d9254.json"
  - ".sqlx/query-4ef49e289ea7b4221dd717f4c739d7989bd2f7c606bed9af6296dbd2b8a3dda5.json"
  - ".sqlx/query-6311b2a0641a24cf81f1880ea085999a9dbc46efd471d363ece9fce9a8c308c4.json"
  - ".sqlx/query-6519cb207ca9d60ff24b4d5276ae50a2e6eef8040871d8410d260e5663b357ad.json"
  - ".sqlx/query-7950ce6e2b4a54b29a3ce7de556da83d60b97a1850e0d961f3befc5c895811f6.json"
  - ".sqlx/query-9124bd250fab5fbb35619a09d4e157743705d203f8d4af65fc0a7877b22dfa36.json"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/features/external-chat/core/chat.ts"
  - "apps/web/src/features/external-chat/queries/production-api.ts"
  - "apps/web/src/features/external-chat/views/external-chat-view.test.tsx"
  - "apps/web/src/features/whatsapp-linked/AGENTS.md"
  - "apps/web/src/features/whatsapp-linked/components/history-import-prompt.tsx"
  - "apps/web/src/features/whatsapp-linked/core/history-import.test.ts"
  - "apps/web/src/features/whatsapp-linked/core/history-import.ts"
  - "apps/web/src/lib/queries/whatsapp-linked/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/whatsAppHistoryImport.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/whatsapp-linked.ts"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
  - "apps/web/tests/functional/whatsapp-linked/fixture.tsx"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/external_chat/src/domain/models.rs"
  - "crates/whatsapp_e2e/src/lib.rs"
  - "crates/whatsapp_e2e/src/test.rs"
  - "crates/whatsapp_e2e/src/test/direct_chats.rs"
  - "crates/whatsapp_linked/AGENTS.md"
  - "crates/whatsapp_linked/src/domain/models.rs"
  - "crates/whatsapp_linked/src/domain/ports.rs"
  - "crates/whatsapp_linked/src/domain/service.rs"
  - "crates/whatsapp_linked/src/domain/session.rs"
  - "crates/whatsapp_linked/src/inbound/router.rs"
  - "crates/whatsapp_linked/src/outbound/pg/accounts.rs"
  - "crates/whatsapp_linked/src/outbound/pg/adoptions.rs"
  - "crates/whatsapp_linked/src/outbound/pg/chats.rs"
  - "crates/whatsapp_linked/src/outbound/pg/session.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/chats.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/lookups.rs"
  - "crates/whatsapp_linked/src/signals.rs"
  - "docs/agent-guide/external.md"
  - "docs/architecture/whatsapp-linked-devices.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/WhatsAppHistoryImport.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/WhatsappImportHistoryData.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/WhatsappImportHistoryResponse.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/WhatsappImportHistoryResponses.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/document_storage_service/src/api/swagger.rs"
  - "services/whatsapp_session_service/AGENTS.md"
  - "services/whatsapp_session_service/src/domain/account.rs"
  - "services/whatsapp_session_service/src/domain/account/backfill.rs"
  - "services/whatsapp_session_service/src/domain/account/test.rs"
  - "services/whatsapp_session_service/src/domain/ports.rs"
  - "services/whatsapp_session_service/src/domain/supervisor.rs"
  - "services/whatsapp_session_service/src/outbound/signals.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/test.rs"
  - "services/whatsapp_session_service/src/replica.rs"
severity: user-facing
source: backfilled
---

# fix(whatsapp): ask the phone for history only when the owner imports

[#9250](https://github.com/macro-inc/macro/pull/9250), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Every request for a chat's earlier messages goes to the owner's phone and wakes WhatsApp on it. On iOS, a request WhatsApp can't finish in the background shows "Syncing with WhatsApp on Other device stopped. Open WhatsApp to resume." The session service retried unanswered imports every five minutes and on every reconnect, with no limit. One account's three chats that never got an answer were asked 165, 136 and 107 times in a day, each one a notification on the phone.

## Fix

The phone is asked only when the owner presses **Import**:

```
chat added with a known message ─▶ waiting_for_phone
                                         │
       bottom-right prompt "Import WhatsApp history … [Import]"
                                         │ POST /whatsapp/history-import
                                         ▼
                        pending + NOTIFY whatsapp_history_requested
                                         ▼
          replica asks the phone page by page (each answer asks for the next)
             ├─ done / partial
             └─ no answer in 60 s ─▶ waiting_for_phone (prompt comes back)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/external-chat/views/external-chat-view.test.tsx`
- `apps/web/src/features/whatsapp-linked/core/history-import.test.ts`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`
- `apps/web/tests/functional/whatsapp-linked/fixture.tsx`

## Prior art

_not recorded_
