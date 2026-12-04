---
pr: 10212
title: "fix(agent-harness): require authentication service key"
date: 2026-11-10
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "docs/runbooks/ai-quota-enforcement.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/config/test.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/scheduling/config.rs"
  - "services/agent_harness_service/src/scheduling/config/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): require authentication service key

[#10212](https://github.com/macro-inc/macro/pull/10212), merged 2026-11-10.

## Symptom

Harness and scheduling could start without the internal authentication key even though linked GitHub token lookups needed it.

## Root cause

The two configs required the key only with billing enabled.

## Fix

Require `AUTHENTICATION_SERVICE_SECRET_KEY` for both configurations and always construct the harness auth client and linked-token provider. Billing settlement remains controlled by its flag.

## How it was found

_not recorded_

## Prevention

Added missing-key coverage in `agent_harness_service/src/config/test.rs` and `src/scheduling/config/test.rs`.

## Prior art

None found.
