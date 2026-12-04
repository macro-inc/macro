---
pr: 2663
title: "fix(agent-schedule-service): wire SYNC_SERVICE_AUTH_KEY env var"
date: 2026-04-17
area: "agent-schedule-service"
crates: []
paths:
  - "infra/stacks/agent-schedule-service/Pulumi.dev.yaml"
  - "infra/stacks/agent-schedule-service/Pulumi.prod.yaml"
  - "infra/stacks/agent-schedule-service/index.ts"
severity: internal
source: enriched
---

# fix(agent-schedule-service): wire SYNC_SERVICE_AUTH_KEY env var

[#2663](https://github.com/macro-inc/macro/pull/2663), merged 2026-04-17.

## Symptom

The agent-schedule-service container crashed at startup with a missing `SYNC_SERVICE_AUTH_KEY` error.

## Root cause

`build_tool_service_context_from_env` required the variable, but the Pulumi stack did not supply it to the task.

## Fix

`infra/stacks/agent-schedule-service/index.ts` supplies the secret reference as a task environment variable and grants the task role access to its ARN. The development and production stack configs provide their respective references.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
