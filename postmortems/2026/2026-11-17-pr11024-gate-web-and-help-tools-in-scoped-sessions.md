---
pr: 11024
title: "fix(agent-sessions): gate web and help tools in scoped sessions"
date: 2026-11-17
area: "agent-sessions"
crates:
  - "agent_correlation"
  - "agent_harness_service"
  - "agent_inmem"
paths:
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/src/scope.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "services/agent_harness_service/src/code_mode/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-sessions): gate web and help tools in scoped sessions

[#11024](https://github.com/macro-inc/macro/pull/11024), merged 2026-11-17.

## Symptom

Scoped agent sessions could use native web search, fetch, and help tools outside their intended tool scope.

## Root cause

The native tool dispatcher skipped the gate for tools that use no user's access. The scope restrictions also omitted web routes.

## Fix

The dispatcher asks the gate about the affected native tools, and the scoped gate rejects them for restricted runs. Scope authorization also covers web fetch and search routes.

## How it was found

_not recorded_

## Prevention

`crates/agent_inmem/src/outbound/rig_engine/test.rs` and `services/agent_harness_service/src/code_mode/test.rs` cover scoped tool admission.

## Prior art

- [#10997](https://github.com/macro-inc/macro/pull/10997): applied the scope policy to remote MCP tools.
