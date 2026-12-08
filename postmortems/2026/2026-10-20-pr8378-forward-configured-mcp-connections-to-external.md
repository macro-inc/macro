---
pr: 8378
title: "fix(macrod): forward configured MCP connections to external agents"
date: 2026-10-20
area: "macrod"
crates:
  - "agent_harness"
  - "coding_agent_worker"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/external_mcp.rs"
  - "crates/agent_harness/src/outbound/egress.rs"
  - "crates/agent_harness/src/outbound/egress/test.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/README.md"
severity: user-facing
source: enriched
---

# fix(macrod): forward configured MCP connections to external agents

[#8378](https://github.com/macro-inc/macro/pull/8378), merged 2026-10-20.

## Symptom

Native external agent sessions could not use the MCP connections selected for their agent.

## Root cause

External session opening and runtime binding replaced the profile's MCP selection with an empty list.

## Fix

Carry the selection from session creation into runtime binding in the harness `open.rs` and `deliver.rs` paths. Advertise selected servers through `external_mcp.rs` with host-reachable proxy URLs and session-scoped credentials.

## How it was found

_not recorded_

## Prevention

Harness tests cover explicit agent selections and configured MCP delivery to an external runtime.

## Prior art

None found.
