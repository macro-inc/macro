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
source: enriched
---

# fix(email): send AI-composed email from the right inbox

[#8010](https://github.com/macro-inc/macro/pull/8010), merged 2026-10-19.

## Symptom

AI-composed email could use an arbitrary connected inbox, and replies could fail with `MessageNotFound` for another accessible inbox.

## Root cause

The email service picked a sending inbox independently of the target thread and validated replies against that inbox alone. The draft UI could also substitute the primary sender before resolving the reply inbox.

## Fix

Resolve the sender in the email domain, preferring an explicit accessible inbox, then the receiving inbox for a reply, then the primary inbox. Validate replies across accessible inboxes, and keep submission and signature selection tied to the resolved sender in the draft UI.

## How it was found

_not recorded_

## Prevention

Add inbox resolution coverage in `crates/email/src/outbound/email_pg_repo/test/sending_inbox.rs` and frontend tests for pending, failed, disconnected, and recovered sender resolution.

## Prior art

None found.
