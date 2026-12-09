---
pr: 10723
title: "fix(infra): let agent-harness-service write its agent git repos"
date: 2026-11-13
area: "infra"
crates: []
paths:
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
severity: internal
source: enriched
---

# fix(infra): let agent-harness-service write its agent git repos

[#10723](https://github.com/macro-inc/macro/pull/10723), merged 2026-11-13.

## Symptom

Inviting an agent teammate in development failed during workspace setup.

## Root cause

The EFS access point mapped clients to root, but its IAM policies did not grant root access, so staging writes ran as an identity without directory write permission.

## Fix

Grant the scoped EFS root action in the task and filesystem policies in `infra/stacks/agent-harness-service/agent_harness_service.ts`. This lets the agent Git service create staging directories through its access point.

## How it was found

Development logs reported a permission denied error while creating the staging directory.

## Prevention

No new regression test added.

## Prior art

None found.
