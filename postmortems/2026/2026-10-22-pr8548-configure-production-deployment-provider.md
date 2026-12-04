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
source: backfilled
---

# fix(agent-harness): configure production deployment provider

[#8548](https://github.com/macro-inc/macro/pull/8548), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Normal production harness deployments need the Doppler provider credential
in the checked-in stack configuration. The one-time cutover also exposed
recovery and deletion-order requirements that must remain documented.

## Fix

- Persist the encrypted production Doppler provider credential.
- Verify full ECS networking and target attachments after a rollback.
- Preview and retire the refresh Lambda before removing its cleanup role
  and security group, waiting for its network interfaces to disappear.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
