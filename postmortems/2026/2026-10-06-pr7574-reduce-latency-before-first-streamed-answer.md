---
pr: 7574
title: "fix(agents): reduce latency before first streamed answer"
date: 2026-10-06
area: "agents"
crates:
  - "agent_harness_service"
  - "agent_session"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/configure-session-model.test.ts"
  - "apps/web/src/features/block-agent/context/configure-session-model.ts"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/first_output.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/service/test/first_output.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "services/agent_harness_service/src/config.rs"
severity: user-facing
source: enriched
---

# fix(agents): reduce latency before first streamed answer

[#7574](https://github.com/macro-inc/macro/pull/7574), merged 2026-10-06.

## Symptom

New agent chats could wait for a publication timer while applying model settings and before showing the first answer. The in-memory default could also route to a different model than the UI displayed.

## Root cause

Runtime control replies and first visible output shared the normal 1.5-second publication batch. The frontend could repeat configuration requests, and the in-memory default model ID lacked its provider qualifier.

## Fix

Publish runtime replies promptly after preceding buffered frames and use a shorter publication window for initial visible output. Reuse `configureSessionModel` to avoid redundant controls and use a provider-qualified default model ID.

## How it was found

Local browser measurements recorded about 4.8 seconds from Enter to readable output before the fix and about 1.4–1.7 seconds afterward for the same explicit model and prompt.

## Prevention

Add session publication coverage in `crates/agent_session/src/domain/service/test/first_output.rs` and frontend cases in `configure-session-model.test.ts` and `resolve-session-id.test.ts`.

## Prior art

None found.
