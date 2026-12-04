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
source: enriched
---

# fix(connectors): recover Pipedream connections the Connect UI never reports

[#8934](https://github.com/macro-inc/macro/pull/8934), merged 2026-10-27.

## Symptom

Connecting an app could close the Connect flow without saving the connection. Native users could also have to click a separate return link after success.

## Root cause

Some providers severed the OAuth popup's opener, preventing the Connect UI from sending success even after account creation. Native handoff waited for manual navigation.

## Fix

The `pipedream_mcp` service can recover a recent connection for the same user and app when the UI closes without success. The native bridge starts the callback automatically, and webhook logging omits the raw payload.

## How it was found

Webhook success events were present for connections whose frontend received only a close event.

## Prevention

`crates/pipedream_mcp/src/domain/service/connect/test.rs`, `crates/pipedream_mcp/src/outbound/api/test.rs`, and the web connect and query tests cover recovery and handoff.

## Prior art

- [#8178](https://github.com/macro-inc/macro/pull/8178): Implemented native authorization through the browser.
