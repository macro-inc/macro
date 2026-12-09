---
pr: 8548
title: "fix(agent-harness): configure production deployment provider"
date: 2026-10-22
area: "agent-harness"
crates: []
paths:
  - "docs/guides/consolidate-agent-services.md"
  - "infra/stacks/agent-harness-service/Pulumi.prod.yaml"
severity: internal
source: enriched
---

# fix(agent-harness): configure production deployment provider

[#8548](https://github.com/macro-inc/macro/pull/8548), merged 2026-10-22.

## Symptom

Routine production agent harness deployments lacked a checked-in provider credential.

## Root cause

`Pulumi.prod.yaml` did not specify the Doppler provider credential needed by the harness stack.

## Fix

The stack configuration adds an encrypted Doppler credential. `docs/guides/consolidate-agent-services.md` records rollback networking checks and the order for retiring the refresh Lambda and its dependencies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
