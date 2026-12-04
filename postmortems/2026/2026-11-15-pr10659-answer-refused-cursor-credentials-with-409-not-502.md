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
source: backfilled
---

# fix(agent-harness): answer refused Cursor credentials with 409, not 502

[#10659](https://github.com/macro-inc/macro/pull/10659), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

When Cursor refuses the connected API key, for example a team-owned service token that gets `403 ERROR_NOT_HIGH_ENOUGH_PERMISSIONS` with `isRetryable: false` from `GET /v1/models`, `POST /agent-harness/agent-models/load` and `/agent-capabilities/discover` return `502 Bad Gateway`. That counts as a server error and trips the 5xx monitor. The picker also shows a generic failure, so the user can't tell they need a different key.

Root cause: `CursorClient::get_json` turned every non-2xx response into an untyped string report. The inbound handlers then mapped every probe failure to 502.

## Fix

- `cursor_cloud_agents`: a 401/403 from Cursor becomes a typed `CursorApiError::CredentialRejected` unless an entry in Cursor's Connect error envelope marks it `isRetryable: true`. Each `details` entry is parsed on its own, so a malformed entry can't hide a retryable one. An unparseable body still counts as a rejection.
- `agent_harness`: adds a `CredentialRejected` variant to the model-load and capability-discovery probe and use-case errors. Inbound, both routes answer `409` with JSON `{ "code": "provider_credential_rejected", "message": … }`. The message tells the user to reconnect Cursor with a personal or service-account API key. 409 already means "fix the Cursor connection" on these routes. 403 means the harness isn't visible, and the web client handles 401 specially, so neither fits. The OpenAPI 409 lists both bodies: plain text when not connected, JSON when the credential is refused.
- `agent_harness_service`: the Cursor provider maps a rejection to `CredentialRejected`, logs a warning with the status and detail, and leaves outages as `Failed` (still 502).
- Regenerates the agent-harness OpenAPI spec, the web client, and the SDK.
- Web: the harness client parses the 409 body. The AgentPicker model list and the effort submenu show the reconnect message instead of the generic error.
- Tests: the credential classifier, using Cursor's real 403 body as the fixture; the domain and inbound mapping; the provider probes against a fake Cursor API; and the web client and picker message.
- Docs: `docs/agent-guide/ai-chat.md`, `docs/architecture/agent-effort.md`.
- Stops tracking three generated `packages/sdk-docs/reference` pages, which the repo gitignores and never commits.

[Cursor model submenu showing the reconnect message](https://cursor.com/agents/bc-8e88f9f3-8b36-5058-bdce-d7f8fafe5b69/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcursor-reconnect-message.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/queries/composer-models.test.ts`
- `apps/web/src/lib/service-clients/service-agent-harness/client.test.ts`

## Prior art

_not recorded_
