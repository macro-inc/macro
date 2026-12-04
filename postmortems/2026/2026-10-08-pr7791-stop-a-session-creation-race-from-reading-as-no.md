---
pr: 7791
title: "fix(agents): stop a session creation race from reading as no access"
date: 2026-10-08
area: "agents"
crates:
  - "agent_session"
  - "entity_access"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-dd820f788c2b5bac399ee256110e3b596af68da7f9d30e4606ba1161e04f8a9d.json"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/agent-session/load-telemetry.ts"
  - "apps/web/src/lib/core/agent-session/recently-created.test.ts"
  - "apps/web/src/lib/core/agent-session/recently-created.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/domain/service/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/agent_session.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "packages/sdk/generated/agent-harness/sdk.gen.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
severity: user-facing
source: enriched
---

# fix(agents): stop a session creation race from reading as no access

[#7791](https://github.com/macro-inc/macro/pull/7791), merged 2026-10-08.

## Symptom

A freshly created agent session could show a permanent access denial with no Retry.

## Root cause

The first read could reach the harness before the row was visible, and the harness returned the same response for missing and unauthorized sessions.

## Fix

Return 404 for missing sessions and 401 for denied access. Retry a refusal for a session created by the current tab, then expose a retryable load error if the retries expire.

## How it was found

Production traces showed that 16 of 25 access denials were for sessions less than 12 seconds old.

## Prevention

Updated missing and denied access coverage in `entity_access/src/domain/service/test.rs` and creation retry cases in `core/agent-session/AgentSession.test.ts`.

## Prior art

None found.
