---
pr: 10659
title: "fix(agent-harness): answer refused Cursor credentials with 409, not 502"
date: 2026-11-15
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "cursor_cloud_agents"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/agents-view/queries/composer-models.test.ts"
  - "apps/web/src/features/agents-view/queries/composer-models.ts"
  - "apps/web/src/features/block-agent/component/AgentModelMenuItem.tsx"
  - "apps/web/src/lib/queries/agents/probe-errors.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/credentialRejectedResponse.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_harness/src/domain/capability_discovery.rs"
  - "crates/agent_harness/src/domain/capability_discovery/test.rs"
  - "crates/agent_harness/src/domain/model_load.rs"
  - "crates/agent_harness/src/domain/model_load/test.rs"
  - "crates/agent_harness/src/inbound/capability_discovery.rs"
  - "crates/agent_harness/src/inbound/capability_discovery/test.rs"
  - "crates/agent_harness/src/inbound/model_load.rs"
  - "crates/agent_harness/src/inbound/model_load/test.rs"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
  - "crates/cursor_cloud_agents/src/api/wire.rs"
  - "crates/cursor_cloud_agents/src/domain/error.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/architecture/agent-effort.md"
  - "packages/sdk/generated/agent-harness/index.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/src/api/swagger.rs"
  - "services/agent_harness_service/src/model_providers/cursor.rs"
  - "services/agent_harness_service/src/model_providers/cursor/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): answer refused Cursor credentials with 409, not 502

[#10659](https://github.com/macro-inc/macro/pull/10659), merged 2026-11-15.

## Symptom

Model loading and capability discovery returned HTTP 502 for rejected provider credentials, and the composer showed only a generic failure.

## Root cause

In `CursorClient::get_json`, non-success HTTP responses became untyped errors. The harness mapped probe failures uniformly to bad gateway.

## Fix

Classify non-retryable authentication refusals as `CredentialRejected` in the provider client. Map them to a typed 409 in the harness and show a reconnect message in the composer.

## How it was found

The provider's non-retryable 403 was observed returning 502 and counting against server-error monitoring.

## Prevention

Add classifier coverage in `cursor_cloud_agents/src/api/test.rs`, handler tests for model load and discovery, and `composer-models.test.ts`.

## Prior art

- [#7903](https://github.com/macro-inc/macro/pull/7903): Earlier fix to distinguish missing provider credentials from gateway errors on the same routes.
