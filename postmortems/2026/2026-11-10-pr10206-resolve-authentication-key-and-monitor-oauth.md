---
pr: 10206
title: "fix(agent-harness): resolve authentication key and monitor OAuth failures"
date: 2026-11-10
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "docs/runbooks/ai-quota-enforcement.md"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/index.ts"
  - "infra/stacks/monitoring/monitors/oauth.ts"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/cognition/config.rs"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/config/test.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/scheduling/config.rs"
  - "services/agent_harness_service/src/scheduling/config/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): resolve authentication key and monitor OAuth failures

[#10206](https://github.com/macro-inc/macro/pull/10206), merged 2026-11-10.

## Symptom

Linked GitHub accounts could be unavailable to MCP because the harness received unauthorized responses from the authentication service.

## Root cause

The harness used the AWS secret's name as `x-internal-auth-key` instead of resolving its value.

## Fix

Harness, cognition, and scheduling configuration resolve the authentication key before constructing internal clients. The monitoring stack adds focused alerts for OAuth token lookup, connector flow, and client credential failures.

## How it was found

_not recorded_

## Prevention

`services/agent_harness_service/src/config/test.rs` and `src/scheduling/config/test.rs` cover deployed secret resolution and direct local values.

## Prior art

None found.
