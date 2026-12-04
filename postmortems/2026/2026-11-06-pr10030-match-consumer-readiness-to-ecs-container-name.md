---
pr: 10030
title: "fix(crm): match consumer readiness to ECS container name"
date: 2026-11-06
area: "crm"
crates: []
paths:
  - ".github/scripts/crm-deployment.test.ts"
  - ".github/scripts/wait-crm-email-consumers.ts"
  - "infra/stacks/email-service/AGENTS.md"
  - "infra/stacks/email-service/index.ts"
  - "infra/stacks/email-service/pubsub_workers.ts"
severity: internal
source: backfilled
---

# fix(crm): match consumer readiness to ECS container name

[#10030](https://github.com/macro-inc/macro/pull/10030), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

The email consumer readiness gate expected the worker family name, but AWSX names the ECS container from its `containers` map key. The deployed container is `service`, so the expected-container lookup could never succeed and blocked DSS and web deployment.

Task: https://macro.com/app/task/01a1b2da-ce3a-77c2-a678-b70462a6283f

## Fix

- Share the existing container map key with the exported expected consumer metadata.
- Report bounded, allowlisted readiness blockers and observations while waiting and at timeout.
- Cover the real infrastructure wiring and diagnostic limits, retaining exact task revision, immutable image, health, capacity, old-task termination and deadline checks.

The automatic pipeline selects all enabled services and rebuilds web on every main push, so the next successful run includes the previously skipped DSS and web deployment. The failed run did not capture readiness snapshots; this correction does not establish that every other runtime predicate already passes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `.github/scripts/crm-deployment.test.ts`

## Prior art

_not recorded_
