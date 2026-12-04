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
source: backfilled
---

# fix(agent-harness): require authentication service key

[#10212](https://github.com/macro-inc/macro/pull/10212), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Harness and scheduling configuration still accepted a missing authentication
service key while billing was disabled. The key also backs linked GitHub
token lookups and must be available independently of billing settings.

## Fix

- Require `AUTHENTICATION_SERVICE_SECRET_KEY` in both configs, matching
  cognition, while preserving startup resolution through Secrets Manager.
- Always construct the harness authentication client and linked-token
  provider; keep settlement controlled by the billing flag.
- Cover missing-key rejection with billing enabled and disabled, and update
  configuration guidance.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
