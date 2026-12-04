---
pr: 8965
title: "fix(whatsapp-session): depend on the datadog_agent sidecar by its real name"
date: 2026-10-28
area: "whatsapp-session"
crates: []
paths:
  - "infra/stacks/whatsapp-session-service/index.ts"
  - "infra/stacks/whatsapp-session-service/service.ts"
severity: internal
source: backfilled
---

# fix(whatsapp-session): depend on the datadog_agent sidecar by its real name

[#8965](https://github.com/macro-inc/macro/pull/8965), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The first dev deploy of whatsapp-session-service failed to register its
task definition: the service container depended on `datadog-agent`, but
`withTelemetry` names the sidecar `datadog_agent` (as in every deployed
task definition).

## Fix

- Depend on `datadog_agent`.
- Update the stack's config comment: Doppler carries only `DATABASE_URL`,
  and the service derives the KMS alias from `ENVIRONMENT`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
