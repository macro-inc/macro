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
source: enriched
---

# fix(whatsapp-session): depend on the datadog_agent sidecar by its real name

[#8965](https://github.com/macro-inc/macro/pull/8965), merged 2026-10-28.

## Symptom

The first development deployment of the session service failed to register its ECS task definition.

## Root cause

`service.ts` depended on `datadog-agent`, while `withTelemetry` named the sidecar `datadog_agent`.

## Fix

Use the actual sidecar name in `infra/stacks/whatsapp-session-service/service.ts`. Update the stack configuration comment to describe the environment-derived KMS alias.

## How it was found

The development task registration failed on the missing dependency container.

## Prevention

No new regression test added.

## Prior art

None found.
