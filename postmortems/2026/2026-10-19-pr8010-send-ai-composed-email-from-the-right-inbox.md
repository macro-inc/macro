---
pr: 8010
title: "fix(email): send AI-composed email from the right inbox"
date: 2026-10-19
area: "email"
crates:
  - "complete_graph"
  - "docs"
  - "email"
  - "soup"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/get-thread.mdx"
  - "apps/docs/AI/mcp/tools/send-confirmed-email.mdx"
  - "apps/docs/AI/mcp/tools/send-email.mdx"
  - "apps/web/src/features/block-agent/component/parts/UserToolCall.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SendEmail.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/email/ChatCompose.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/email/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/email/DraftComposer.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/email/sending-inbox.test.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/email/sending-inbox.ts"
  - "apps/web/src/lib/queries/email/keys.ts"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/fixtures/email_sending_inbox.sql"
  - "crates/email/src/domain/models/error.rs"
  - "crates/email/src/domain/models/link.rs"
  - "crates/email/src/domain/models/mod.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/sending_inbox.rs"
  - "crates/email/src/domain/service/sending_inbox/test.rs"
  - "crates/email/src/inbound/toolset.rs"
  - "crates/email/src/inbound/toolset/get_thread.rs"
  - "crates/email/src/inbound/toolset/send_email.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/link.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/sending_inbox.rs"
  - "crates/soup/src/inbound/axum_router/tests.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): send AI-composed email from the right inbox

[#8010](https://github.com/macro-inc/macro/pull/8010), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

AI-composed email could use an arbitrary connected inbox. Replies could also fail with `MessageNotFound` when the target belonged to another accessible inbox, because validation received only the sending inbox.

The draft card could silently replace an unavailable explicit sender, or show the primary inbox and its signature while the reply's receiving inbox was still unresolved.

## Fix

The email domain resolves the sending inbox in order: an explicitly named accessible address, the reply target's receiving inbox, then the caller's primary inbox. Reply validation receives the complete accessible inbox set. Unknown explicit addresses are rejected with the available choices.

The composer preserves explicit sender choices. Implicit replies wait for the receiving inbox before displaying a sender or signature and enabling submission. An implicit sender stays omitted from tool arguments so the backend retains authority over the default.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/component/tool/email/DraftComposer.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/email/sending-inbox.test.ts`
- `crates/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
