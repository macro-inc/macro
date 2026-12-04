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
source: backfilled
---

# fix(macrod): forward configured MCP connections to external agents

[#8378](https://github.com/macro-inc/macro/pull/8378), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Agents running through macrod and Herdr could not access MCPs connected in Macro, including Datadog. External runtime binding replaced the session's MCP selection with an empty list and advertised only internal and preview servers.

## Fix

- Preserve the agent profile's MCP selection when creating an external session and use that policy when the runtime binds.
- Advertise the complete selected MCP list through the existing egress proxy, retaining host-reachable URLs and session-scoped credentials.
- Add regression coverage for Datadog delivery, explicit agent selections, and custom MCP proxy URLs; update the macrod README and crate guides.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
