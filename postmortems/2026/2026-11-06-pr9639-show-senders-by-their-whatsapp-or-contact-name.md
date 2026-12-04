---
pr: 9639
title: "fix(whatsapp): show senders by their WhatsApp or contact name, else their number"
date: 2026-11-06
area: "whatsapp"
crates:
  - "external_chat"
  - "sdk"
  - "web"
  - "whatsapp_linked"
  - "whatsapp_session_service"
paths:
  - ".sqlx/query-479c4c80b527829ca62721ebd23088a3034d1c6df5cf8a8925987c20861d6a83.json"
  - ".sqlx/query-818369eddef874b02a661c3b492d2e0417aa3609c66504a29f7ab9ff804f4330.json"
  - ".sqlx/query-8b72963a6fab59024fce52a709f653d6817463b2dd284700e5b26b3c11892ecd.json"
  - ".sqlx/query-d433f0aafd31e2b78ceade42238cc916b96058c004dda693c57af7d39273fd38.json"
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/queries/production-api.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/externalChatParticipant.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
  - "crates/external_chat/AGENTS.md"
  - "crates/external_chat/src/domain/ports.rs"
  - "crates/external_chat/src/domain/service/timeline.rs"
  - "crates/external_chat/src/domain/timeline.rs"
  - "crates/external_chat/src/domain/timeline/view.rs"
  - "crates/external_chat/src/domain/timeline/view/test.rs"
  - "crates/external_chat/src/outbound/pg/timeline.rs"
  - "crates/whatsapp_linked/AGENTS.md"
  - "crates/whatsapp_linked/src/domain/ports.rs"
  - "crates/whatsapp_linked/src/domain/provider.rs"
  - "crates/whatsapp_linked/src/outbound/pg/groups.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/names.rs"
  - "docs/agent-guide/external.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/whatsapp_session_service/AGENTS.md"
  - "services/whatsapp_session_service/src/outbound/whatsapp.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/events.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/events/test.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/events/test/names.rs"
severity: user-facing
source: enriched
---

# fix(whatsapp): show senders by their WhatsApp or contact name, else their number

[#9639](https://github.com/macro-inc/macro/pull/9639), merged 2026-11-06.

## Symptom

History imports could show group senders as WhatsApp participant with a generic avatar despite available contact names.

## Root cause

`inbound_message` used only the message's push name, often missing in history pages, and the timeline converted a null name straight to a placeholder.

## Fix

The sender lookup uses stored provider or contact names and falls back to the phone number when available. The external chat timeline and client use the resolved sender identity.

## How it was found

The PR body traces the generic labels to imported history despite names already present in the contact store.

## Prevention

`whatsapp_linked/src/outbound/pg/test/names.rs`, `whatsapp_session_service` event `test/names.rs`, and `external_chat` timeline `view/test.rs` cover name resolution.

## Prior art

- [#9036](https://github.com/macro-inc/macro/pull/9036): Fixed presentation for senders bound to an app user.
