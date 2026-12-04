---
pr: 6214
title: "fix(agent-harness): source Redis config from Doppler"
date: 2026-09-04
area: "agent-harness"
crates: []
paths:
  - "infra/stacks/agent-harness-service/Pulumi.dev.yaml"
  - "infra/stacks/agent-harness-service/Pulumi.prod.yaml"
  - "infra/stacks/agent-harness-service/index.ts"
severity: internal
source: enriched
---

# fix(agent-harness): source Redis config from Doppler

[#6214](https://github.com/macro-inc/macro/pull/6214), merged 2026-09-04.

## Symptom

Agent harness tasks failed to start after Redis command routing rolled out.

## Root cause

`infra/stacks/agent-harness-service/index.ts` injected standalone `REDIS_URI`, but `macro_config` read exclusively from `APP_SECRETS_JSON` when present.

## Fix

The service receives the Redis URI through its Doppler configuration. The Pulumi stack removes the unused standalone environment value and cache secret settings.

## How it was found

The failures appeared during startup after the Redis routing rollout.

## Prevention

No new regression test added.

## Prior art

- [#6195](https://github.com/macro-inc/macro/pull/6195): Introduced Redis-based command routing for the harness.
