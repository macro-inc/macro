---
pr: 979
title: "fix(ai): point users to Settings → Integrations, not Settings → Connections"
date: 2026-12-11
area: "ai"
crates:
  - "integrations"
  - "connectors_e2e"
  - "agent_inmem"
  - "sdk"
  - "web"
  - "document_storage_service"
  - "docs"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine/test/flag_off_typescript.json"
  - "crates/integrations/integrations/core/src/tools.rs"
  - "crates/integrations/integrations/inbound/src/toolset/test.rs"
  - "crates/testing/connectors_e2e/tests/connectors.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/setup-cards.md"
  - "docs/runbooks/slack-live-channel-import.md"
  - "packages/sdk/src/entities/connected-apps/namespace.ts"
  - "postmortems/2026/2026-12-11-pr979-point-users-to-settings-integrations-not-settings-connections.md"
  - "services/document_storage_service/src/api/documents/template/advanced_task_features.md"
severity: user-facing
source: written
---

# fix(ai): point users to Settings → Integrations, not Settings → Connections

[#979](https://github.com/macro-inc/macro-internal/pull/979).

## Symptom

After adding a connected app that still needed sign-in, Macro's agent told the
user to open Settings → Connections, which no settings page is called.

## Root cause

The settings tab was renamed Integrations (its URL slug stayed `connections`),
but the `ConnectMcpServer` description and result summaries, which agents relay
verbatim, and the SDK's `connectedApps.addServer` docs kept the old name.

## Fix

Every user- or agent-facing "Settings → Connections" now says
"Settings → Integrations", and the task template's link text names the
Integrations page.

## How it was found

Team report of the agent's reply; the phrase found by searching the repo.

## Prevention

The toolset unit test asserts the summary names Settings → Integrations.

## Prior art

_not recorded_
