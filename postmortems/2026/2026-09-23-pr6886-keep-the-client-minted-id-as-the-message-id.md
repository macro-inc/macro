---
pr: 6886
title: "fix(messages): keep the client-minted id as the message id"
date: 2026-09-23
area: "messages"
crates:
  - "agent_harness"
  - "agent_session"
  - "authentication_service"
  - "bots"
  - "channel_bots"
  - "channels"
  - "documents"
  - "messages"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-agent/CHANNEL_BLOCK_NOTES.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "apps/web/src/features/sharing/ios-share-sheet/IosShareSheet.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
  - "apps/web/src/lib/core/util/channels.ts"
  - "apps/web/src/lib/queries/messages/document-messages.ts"
  - "apps/web/src/lib/queries/messages/mutations.ts"
  - "apps/web/src/lib/queries/messages/reconcile.ts"
  - "apps/web/src/lib/queries/messages/tests/mutations.test.tsx"
  - "apps/web/src/lib/queries/messages/tests/sync.test.ts"
  - "apps/web/src/lib/queries/messages/thread-preview.ts"
  - "apps/web/src/lib/queries/messages/thread-replies.ts"
  - "apps/web/src/lib/queries/messages/timeline.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/postMessage.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/postMessageId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_harness/src/outbound/channel_announcer.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/bots/src/inbound/channel_webhook_router.rs"
  - "crates/channel_bots/src/domain/service.rs"
  - "crates/channels/src/domain/message_commands.rs"
  - "crates/channels/src/inbound/toolset/send_channel_message.rs"
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/inbound/toolset/reply_to_document_comment.rs"
  - "crates/messages/src/domain/models.rs"
  - "crates/messages/src/domain/ports.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/messages/src/domain/service/test.rs"
  - "crates/messages/src/inbound/axum_router.rs"
  - "crates/messages/src/outbound/pg_message_repo.rs"
  - "crates/messages/src/outbound/pg_message_repo/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/authentication_service/src/service/user/support_channel_welcome.rs"
severity: user-facing
source: enriched
---

# fix(messages): keep the client-minted id as the message id

[#6886](https://github.com/macro-inc/macro/pull/6886), merged 2026-09-23.

## Symptom

Copying a link to a newly posted comment or channel message could produce a link to an ID that never existed on the server.

## Root cause

The optimistic cache inserted a random placeholder ID and only swapped in the server-assigned ID after the request completed.

## Fix

Generate the final UUIDv7 with `newMessageId` and send it as the message ID and realtime nonce. Validate supplied IDs in the messages service, reject collisions and retain a returned-ID fallback for older servers.

## How it was found

_not recorded_

## Prevention

Update optimistic send coverage in `lib/queries/messages/tests/mutations.test.tsx` and add service and repository cases in `crates/messages/src/domain/service/test.rs` and `outbound/pg_message_repo/test.rs`.

## Prior art

None found.
