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
source: enriched
---

# fix(claude-cloud): discover Fable through the models API

[#6595](https://github.com/macro-inc/macro/pull/6595), merged 2026-09-18.

## Symptom

Claude Cloud model selection did not reliably expose the available models or launch with the chosen model.

## Root cause

The harness did not use the authenticated Models API as the source for its model choices or carry the parsed selected model through session creation.

## Fix

Load model choices using the authenticated provider and use the selected model from the session row in `crates/agent_harness/src/domain/claude.rs`. Preserve the configured harness option in `apps/web/src/features/settings/Agents.tsx`.

## How it was found

_not recorded_

## Prevention

Update `Agents.test.tsx`, the harness model loading and creation tests, and the Claude Cloud model and HTTP tests.

## Prior art

None found.
