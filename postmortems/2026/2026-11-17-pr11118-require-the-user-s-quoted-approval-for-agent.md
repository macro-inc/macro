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
source: backfilled
---

# fix(external-chat): require the user's quoted approval for agent program sends

[#11118](https://github.com/macro-inc/macro/pull/11118), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

An agent's program can send to an external chat (WhatsApp) from the user's
own account. Code-mode SDK requests (agent sessions and public MCP) and
agent-signed tokens authenticate as Macro API credentials, which
`external_chat`'s `authority` maps to `UserApiToken`, and that may send. The
only refused case (`Automation`, a session token carrying `agent_id`) never
occurs. So a program could message the user's contacts without the user
seeing the message, while the same program must quote the user's approval to
send email (`refuse_program_send`).

## Fix

The email rule, applied to the external chat send route:

```
POST /external-chats/{id}/sends
  is_agent_run(attribution, headers)      (agent token or x-macro-code-execution)
    && userConfirmation blank or absent  -> 403 confirmation_required
  otherwise                              -> send as before
```

Owner routines (routine-signed, no header), the person's session and API
key, and account-manager keys are unchanged: scheduled owner routines keep
sending.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
