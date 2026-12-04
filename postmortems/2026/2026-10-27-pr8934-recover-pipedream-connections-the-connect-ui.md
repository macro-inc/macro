---
pr: 8934
title: "fix(connectors): recover Pipedream connections the Connect UI never reports"
date: 2026-10-27
area: "connectors"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "code_execution"
  - "pipedream_mcp"
  - "sdk"
  - "sdk-docs"
  - "src"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/pipedream/connect-browser.test.ts"
  - "apps/web/src/lib/core/pipedream/connect-browser.ts"
  - "apps/web/src/lib/core/pipedream/connect-native.test.tsx"
  - "apps/web/src/lib/core/pipedream/connect-native.tsx"
  - "apps/web/src/lib/queries/pipedream-connectors.test.ts"
  - "apps/web/src/lib/queries/pipedream-connectors.ts"
  - "apps/web/src/lib/service-clients/service-cognition/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/pipedreamRecoverRequest.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/pipedreamRecoverRequestServerName.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/pipedream_mcp/Cargo.toml"
  - "crates/pipedream_mcp/src/domain/models.rs"
  - "crates/pipedream_mcp/src/domain/ports.rs"
  - "crates/pipedream_mcp/src/domain/service/connect.rs"
  - "crates/pipedream_mcp/src/domain/service/connect/test.rs"
  - "crates/pipedream_mcp/src/inbound/axum_router.rs"
  - "crates/pipedream_mcp/src/outbound/api.rs"
  - "crates/pipedream_mcp/src/outbound/api/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/settings.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/PipedreamRecoverRequest.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/RecoverPipedreamMcpConnectionData.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/RecoverPipedreamMcpConnectionError.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/RecoverPipedreamMcpConnectionErrors.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/RecoverPipedreamMcpConnectionResponse.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/type-aliases/RecoverPipedreamMcpConnectionResponses.md"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/sdk.gen.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/agent_harness_service/src/cognition/api/swagger.rs"
severity: user-facing
source: backfilled
---

# fix(connectors): recover Pipedream connections the Connect UI never reports

[#8934](https://github.com/macro-inc/macro/pull/8934), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Connecting a Pipedream app often ends with nothing saved, on web and native.

- Pipedream's hosted Connect UI runs OAuth in a popup and waits for that popup
  to message back. When a provider's pages sever the popup's opener, the popup
  closes and Connect returns to its start screen without posting `success`.
  Pipedream still creates the account (our webhook logs `CONNECTION_SUCCESS`),
  but the client only sees `close` and never registers it. Apps on Pipedream's
  server-side relay list (Slack among them) are unaffected, so the failure looks
  intermittent.
- In the native apps, even a reported success only reached the app after the
  user clicked **Return to Macro** on the browser handoff page.
- The webhook logged Pipedream's payload verbatim, including the Connect token
  and the account's name and external id.

## Fix

```
Connect UI ── success(account_id) ──▶ /pipedream/mcp/complete   (unchanged)
          └── close (no success) ───▶ /pipedream/mcp/recover
                                        list accounts for user + app
                                        newest created ≤ 15 min ago, not stored
                                        verify + store as /complete would
                                      404 ─▶ 'closed'   200 ─▶ 'connected'
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/pipedream/connect-browser.test.ts`
- `apps/web/src/lib/core/pipedream/connect-native.test.tsx`
- `apps/web/src/lib/queries/pipedream-connectors.test.ts`

## Prior art

_not recorded_
