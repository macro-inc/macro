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
source: backfilled
---

# fix(external-chat): name WhatsApp people by contact name, WhatsApp name, then number

[#9724](https://github.com/macro-inc/macro/pull/9724), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

In WhatsApp timelines, senders, poll voters and members without a stored WhatsApp name showed as "WhatsApp participant", and reactors were never named at all ("1 other person"):

- History messages (and poll votes) carry no WhatsApp push name, so their senders were stored with `display_name = NULL`. In dev, 13 of 13 history messages had an unnamed sender.
- The timeline SQL fell back to the literal `'WhatsApp participant'` even when the person's phone alias was known, and never consulted the owner's own contact names (they live only in `whatsapp_chat`, the chat list).
- Reactions reported counts only.

## Fix

- **Session service**: `complete_sender_name` fills a missing sender name from the account's contact store for either the LID or the phone address. Contact-store failures warn and allow ingestion to continue unnamed. Roster reads complete missing participant names from the same contacts.
- **Read-time naming** (`whatsapp_linked::domain::people::ChatNames`): every person a page shows (sender, reactor, voter, mention, system line, member) goes by the chat owner's chat-list name for any of their aliases (their address book), then their WhatsApp name, then their phone number. `ChatProvider::people` now also takes stored person ids; `external_chat`'s SQL no longer names anyone.
- **Reactions** list their `reactors` (`ExternalChatReaction.count` is replaced; storage client and SDK regenerated). The channel `ReactionChip` tooltip names reactors outside Macro.

Names are resolved on read, so existing rows need no backfill or migration. Only senders of already-imported history whom the owner hasn't saved still show their number instead of their push name until a later message, roster sync or history import provides their name.



MACRO-4794

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/tests/reactions.test.tsx`
- `apps/web/src/features/external-chat/core/message-data.test.ts`
- `apps/web/src/features/external-chat/queries/production-api.test.ts`
- `apps/web/src/features/external-chat/tests/fake-capabilities.ts`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
