---
pr: 6529
title: "fix(agents): enable hosted Claude browser sign-in"
date: 2026-09-17
area: "agents"
crates:
  - "agent_harness_service"
  - "claude_cloud_agents"
  - "src"
  - "web"
paths:
  - ".sqlx/query-0c69d12ce11ea87b4856ccb20039ec6f045f2753d3c27a5243b5d7debc124a75.json"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.ts"
  - "apps/web/src/features/claude-connection/components/connection-card.test.tsx"
  - "apps/web/src/features/claude-connection/components/connection-card.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "crates/claude_cloud_agents/src/domain/auth.rs"
  - "crates/claude_cloud_agents/src/domain/auth/test.rs"
  - "crates/claude_cloud_agents/src/domain/credentials.rs"
  - "crates/claude_cloud_agents/src/domain/credentials/test.rs"
  - "crates/claude_cloud_agents/src/domain/credentials/test_support.rs"
  - "crates/claude_cloud_agents/src/outbound/credentials.rs"
  - "crates/claude_cloud_agents/src/outbound/postgres.rs"
  - "crates/claude_cloud_agents/src/outbound/postgres/test.rs"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/CLAUDE_CLOUD_DEMO.md"
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(agents): enable hosted Claude browser sign-in

[#6529](https://github.com/macro-inc/macro/pull/6529), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

Browser sign-in state in `claude_cloud_agents/src/domain/auth.rs` was kept in a local in-memory attempt map.

## Fix

Move owner-bound pending consent to the shared connection store and durably consume its verifier. Update the connection UI to show sign-in availability for the deployment.

## How it was found

_not recorded_

## Prevention

Updated auth, credential, and Postgres tests under `crates/claude_cloud_agents/src/`, along with connection and settings UI tests.

## Prior art

None found.
