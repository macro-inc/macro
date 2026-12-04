---
pr: 6595
title: "fix(claude-cloud): discover Fable through the models API"
date: 2026-09-18
area: "claude-cloud"
crates:
  - "agent_harness"
  - "claude_cloud_agents"
  - "examples"
  - "src"
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "crates/agent_harness/src/domain/claude.rs"
  - "crates/agent_harness/src/domain/claude/test.rs"
  - "crates/agent_harness/src/domain/model_load/test.rs"
  - "crates/claude_cloud_agents/examples/smoke.rs"
  - "crates/claude_cloud_agents/src/domain/models.rs"
  - "crates/claude_cloud_agents/src/domain/models/test.rs"
  - "crates/claude_cloud_agents/src/domain/ports.rs"
  - "crates/claude_cloud_agents/src/domain/service.rs"
  - "crates/claude_cloud_agents/src/domain/service/test.rs"
  - "crates/claude_cloud_agents/src/inbound/acp/test.rs"
  - "crates/claude_cloud_agents/src/inbound/acp/test/mcp.rs"
  - "crates/claude_cloud_agents/src/outbound/http.rs"
  - "crates/claude_cloud_agents/src/outbound/http/test.rs"
  - "docs/CLAUDE_CLOUD_DEMO.md"
severity: user-facing
source: backfilled
---

# fix(claude-cloud): discover Fable through the models API

[#6595](https://github.com/macro-inc/macro/pull/6595), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Load Claude Cloud model choices directly from the authenticated Models API and start sessions with the selected model while preserving the correct harness selection.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Agents.test.tsx`

## Prior art

_not recorded_
