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
source: backfilled
---

# fix(agent-harness): resolve authentication key and monitor OAuth failures

[#10206](https://github.com/macro-inc/macro/pull/10206), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

The harness sent a Secrets Manager name as `x-internal-auth-key`, so
authentication-service requests returned 401. Linked GitHub token lookups
reused that client, leaving successful account links unavailable to MCP.
The harness task role already grants access to the secret.

OAuth connection failures also need dedicated monitoring: suppressed
lookup errors and low-volume provider failures can miss general service
error thresholds.

## Fix

- Resolve the authentication key in the harness, cognition, and
  scheduling configs before constructing authentication clients.
- Cover deployed secret resolution in the harness and scheduling config
  tests; keep direct local keys working.
- Add three production Datadog log monitors through the existing
  non-paging GoAlert route: linked-token failures (3 in 15 minutes),
  native MCP/Pipedream connection failures (3 in an hour), and OAuth
  client-credential rejection codes (1 in 15 minutes).
- Exclude explicit consent cancellations from the connection-flow alert;
  ordinary 401 challenges and expired user grants do not trigger the
  client-credential alert.
- Document configuration, alert thresholds, triage, and coverage limits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
