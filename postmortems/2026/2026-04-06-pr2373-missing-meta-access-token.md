---
pr: 2373
title: "fix(analytics): missing meta access token"
date: 2026-04-06
area: "analytics"
crates: []
paths:
  - "infra/stacks/authentication-service/Pulumi.dev.yaml"
  - "infra/stacks/authentication-service/Pulumi.prod.yaml"
  - "infra/stacks/authentication-service/index.ts"
severity: internal
source: enriched
---

# fix(analytics): missing meta access token

[#2373](https://github.com/macro-inc/macro/pull/2373), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

The authentication service's `index.ts` had the lookup for `META_ACCESS_TOKEN` commented out.

## Fix

The development and production stack files now configure the secret reference. `index.ts` reads it from Secrets Manager and passes it to the service.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
