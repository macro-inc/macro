---
pr: 6550
title: "fix(agents): allow MCP gateway in Claude cloud environments"
date: 2026-09-17
area: "agents"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "claude_cloud_agents"
  - "src"
paths:
  - "crates/agent_harness/src/domain/claude.rs"
  - "crates/agent_harness/src/domain/claude/test.rs"
  - "crates/claude_cloud_agents/src/domain/environment.rs"
  - "crates/claude_cloud_agents/src/domain/environment/test.rs"
  - "crates/claude_cloud_agents/src/domain/mod.rs"
  - "crates/claude_cloud_agents/src/domain/model.rs"
  - "crates/claude_cloud_agents/src/domain/ports.rs"
  - "crates/claude_cloud_agents/src/outbound/http.rs"
  - "docs/CLAUDE_CLOUD_DEMO.md"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agents): allow MCP gateway in Claude cloud environments

[#6550](https://github.com/macro-inc/macro/pull/6550), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Allow the configured MCP gateway in the connected owner's Claude cloud environment before creating sessions, preserving existing network settings and keeping setup failures retryable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
