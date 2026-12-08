---
pr: 8934
title: "fix(connectors): recover hosted connector connections the Connect UI never reports"
date: 2026-10-27
area: "connectors"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "code_execution"
  - "sdk"
  - "sdk-docs"
  - "src"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/service-clients/service-cognition/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/settings.md"
  - "packages/sdk-docs/reference/generated/cognition/types.gen/README.md"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/sdk.gen.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/agent_harness_service/src/cognition/api/swagger.rs"
severity: user-facing
source: "written"
---

# fix(connectors): recover hosted connector connections the Connect UI never reports

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#8934](https://github.com/macro-inc/macro/pull/8934), merged 2026-10-27.

## Symptom

Connecting an app could close the Connect flow without saving the connection. Native users could also have to click a separate return link after success.

## Root cause

Some providers severed the OAuth popup's opener, preventing the Connect UI from sending success even after account creation. Native handoff waited for manual navigation.

## Fix

The retired hosted connector service can recover a recent connection for the same user and app when the UI closes without success. The native bridge starts the callback automatically, and webhook logging omits the raw payload.

## How it was found

Webhook success events were present for connections whose frontend received only a close event.

## Prevention

The retired connector’s connection recovery and API tests, and the web connect and query tests cover recovery and handoff.

## Prior art

- [#8178](https://github.com/macro-inc/macro/pull/8178): Implemented native authorization through the browser.
