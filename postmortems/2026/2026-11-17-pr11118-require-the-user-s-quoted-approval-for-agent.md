---
pr: 11118
title: "fix(external-chat): require the user's quoted approval for agent program sends"
date: 2026-11-17
area: "external-chat"
crates:
  - "external_chat"
  - "sdk"
  - "sdk-mcp"
  - "web"
  - "whatsapp_e2e"
  - "whatsapp_linked"
paths:
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/externalChatSendReply.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/externalChatSendReplyUserConfirmation.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/external_chat/AGENTS.md"
  - "crates/external_chat/src/domain/models.rs"
  - "crates/external_chat/src/domain/service.rs"
  - "crates/external_chat/src/domain/service/test.rs"
  - "crates/external_chat/src/inbound/router.rs"
  - "crates/external_chat/src/inbound/router/test.rs"
  - "crates/whatsapp_e2e/src/test.rs"
  - "crates/whatsapp_e2e/src/test/direct_chats.rs"
  - "crates/whatsapp_e2e/src/test/message_types.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/changes.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/communities.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/concurrency.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/deletion.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/direct.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/media.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/timeline.rs"
  - "docs/architecture/external-chats.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/external-chat/chat.ts"
severity: user-facing
source: enriched
---

# fix(external-chat): require the user's quoted approval for agent program sends

[#11118](https://github.com/macro-inc/macro/pull/11118), merged 2026-11-17.

## Symptom

An agent program could send external chat messages from the user's account without a quoted approval.

## Root cause

The external chat send path classified the program's credentials as user API authority and did not apply the agent send confirmation rule.

## Fix

For agent programs, require a nonempty quoted confirmation on the external chat send request. Remove the quote from the stored send intent and its idempotency digest.

## How it was found

_not recorded_

## Prevention

The external chat service test `the_users_quoted_approval_is_not_part_of_the_send` checks that the confirmation stays out of the persisted send.

## Prior art

None found.
