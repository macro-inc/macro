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
source: backfilled
---

# fix(whatsapp): show senders by their WhatsApp or contact name, else their number

[#9639](https://github.com/macro-inc/macro/pull/9639), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

In an added WhatsApp chat, messages from members who aren't the Macro owner showed as "WhatsApp participant" with a grey avatar. #9036 only covered senders bound to a Macro user.

Root cause: the affected messages came from history import (on-demand history pages after the owner's Import). History pages carry almost no WhatsApp names, and their group senders arrive by LID. `inbound_message` copies only the message's own push name into `sender.display_name`, so `reserve_in` stored the person with `display_name` NULL. The account's contact store already held the names (a push-name history sync wrote several hundred push names to it two minutes before the import, plus the address book), but nothing read it for senders. After that, the timeline SQL mapped a NULL name straight to the generic placeholder, even when the sender's phone number was known from the roster pair. The name stayed missing until that member wrote live in the group again.

## Fix

- Session service: a sender without a name takes the contact store's push name for either address, else the address-book or business name (`-` counts as none). Roster reads name LID participants the same way, from one contacts read.
- `whatsapp_linked`: a roster read fills in people still stored without a name. At read time, `people` names any remaining unnamed sender or voter from the roster, the owner's chat with them, else their phone number. Names still update when a later message brings one.
- `external_chat`: stored senders and voters keep an optional name, and `People::stored` resolves it. The SQL no longer substitutes the placeholder, which is now only the last resort.
- Members carry a server-resolved `name`. The web renders it as sent, with no client-side fallback (API types and SDK regenerated).
- Existing NULL rows pick up a name on read right away, and are written on the next message or group sync. No backfill migration.

Builds on #9629 (telemetry), whose commit this branch includes; merge #9629 first. Its `whatsapp.history.page` `push_named` / `contact_named` / `unnamed` counts show the fix working after deploy.

MACRO-4757

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
