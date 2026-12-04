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
source: enriched
---

# fix(agents): allow MCP gateway in Claude cloud environments

[#6550](https://github.com/macro-inc/macro/pull/6550), merged 2026-09-17.

## Symptom

Hosted agent sessions could lack network access to the configured MCP gateway.

## Root cause

The cloud environment preparation in `agent_harness/src/domain/claude.rs` did not ensure the gateway was allowed before session creation.

## Fix

The harness prepares the owner's cloud environment before creating a session. `claude_cloud_agents/src/domain/environment.rs` adds only the configured gateway host to limited allowlists and preserves other settings.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/domain/claude/test.rs` covers preparation and failures. `crates/claude_cloud_agents/src/domain/environment/test.rs` checks that the update preserves existing network settings.

## Prior art

None found.
