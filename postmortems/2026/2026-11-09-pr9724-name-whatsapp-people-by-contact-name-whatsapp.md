---
pr: 9724
title: "fix(external-chat): name WhatsApp people by contact name, WhatsApp name, then number"
date: 2026-11-09
area: "external-chat"
crates:
  - "external_chat"
  - "sdk"
  - "web"
  - "whatsapp_linked"
paths:
  - ".sqlx/query-41c57356ddb6366a815b092ec9ebf923f1610fc25654ddf8f13474cfcc3f848e.json"
  - ".sqlx/query-4f42ab7149c93d87b76d65745285f3bb8259cff28eb75fc0aac71a447bc13393.json"
  - ".sqlx/query-75bf2cc8fcdefd6252aa3339f0a2870c6371b1aeba2b2f954980b94b8024285a.json"
  - ".sqlx/query-8366ea7388eba135a86bc88656011ce02fa8bc5db1b6d7237cfe3ada59bea417.json"
  - ".sqlx/query-a5a05f6858825d3b9f9a78f33b2530c1ad2825361acbe3484d77f087a230ba48.json"
  - ".sqlx/query-dbbb683ad196ce7bc81ea83cbf790847c96f059d5af57d7008e00edd0c5ff17d.json"
  - ".sqlx/query-e26d7d0e7fe47d1b2008a6055658c4681e9e8d8cdcc0df20b66dde134d461882.json"
  - ".sqlx/query-fed3c0726db36e414dbfeaeda5acc3a6bda36eb79ff9a0442395d7f3f63fa8f3.json"
  - "apps/web/src/features/channel/Message/ReactionChip.tsx"
  - "apps/web/src/features/channel/Message/Reactions.tsx"
  - "apps/web/src/features/channel/Message/tests/reactions.test.tsx"
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/core/chat.ts"
  - "apps/web/src/features/external-chat/core/message-data.test.ts"
  - "apps/web/src/features/external-chat/core/message-data.ts"
  - "apps/web/src/features/external-chat/queries/production-api.test.ts"
  - "apps/web/src/features/external-chat/queries/production-api.ts"
  - "apps/web/src/features/external-chat/tests/fake-capabilities.ts"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/lib/core/messages/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/externalChatReaction.ts"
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
  - "crates/whatsapp_linked/src/domain.rs"
  - "crates/whatsapp_linked/src/domain/people.rs"
  - "crates/whatsapp_linked/src/domain/people/test.rs"
  - "crates/whatsapp_linked/src/domain/ports.rs"
  - "crates/whatsapp_linked/src/domain/provider.rs"
  - "crates/whatsapp_linked/src/outbound/pg/groups.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/timeline.rs"
  - "docs/agent-guide/external.md"
  - "docs/architecture/external-chats.md"
  - "docs/architecture/whatsapp-linked-devices.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/external-chat/message.ts"
severity: user-facing
source: enriched
---

# fix(external-chat): name WhatsApp people by contact name, WhatsApp name, then number

[#9724](https://github.com/macro-inc/macro/pull/9724), merged 2026-11-09.

## Symptom

Imported chat timelines showed generic names for some senders, voters, and members, and reaction tooltips did not name reactors.

## Root cause

History did not supply all display names. The timeline SQL used a fixed fallback without consulting contact aliases, and reactions carried only counts.

## Fix

Complete missing names during ingestion where possible. Use `ChatNames` in `whatsapp_linked/src/domain/people` to resolve contact, provider, or phone labels on read. Return reactor identities and render them in `ReactionChip.tsx`.

## How it was found

A development history sample had unnamed senders on all 13 messages observed.

## Prevention

Add naming and timeline tests in `whatsapp_linked/src/domain/people/test.rs` and `outbound/pg/test/timeline.rs`, and reaction label coverage in `features/channel/Message/tests/reactions.test.tsx`.

## Prior art

- [#9639](https://github.com/macro-inc/macro/pull/9639): Earlier work on contact, provider, and phone display names.
- [#9036](https://github.com/macro-inc/macro/pull/9036): Fixed naming for imported messages whose authors already resolve to an app user.
