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
source: enriched
---

# fix(crm): match consumer readiness to ECS container name

[#10030](https://github.com/macro-inc/macro/pull/10030), merged 2026-11-06.

## Symptom

The email consumer readiness gate blocked document storage and web deployments even though the worker container was named and deployed.

## Root cause

The check expected the worker family name, while AWSX uses the task's `containers` map key as the ECS container name.

## Fix

Expose the worker map key from `infra/stacks/email-service/pubsub_workers.ts` and use it in the expected consumer metadata. Add bounded blocker diagnostics to `.github/scripts/wait-crm-email-consumers.ts`.

## How it was found

_not recorded_

## Prevention

`.github/scripts/crm-deployment.test.ts` checks infrastructure naming and readiness diagnostics.

## Prior art

None found.
