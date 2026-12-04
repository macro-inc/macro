---
pr: 406
title: "fix(iac): correctly grab secret string for fusionauth_client_id in notification service"
date: 2025-12-02
area: "iac"
crates: []
paths:
  - "infra/stacks/notification-service/index.ts"
severity: internal
source: enriched
---

# fix(iac): correctly grab secret string for fusionauth_client_id in notification service

[#406](https://github.com/macro-inc/macro/pull/406), merged 2025-12-02.

## Symptom

_not recorded_

## Root cause

The notification service stack in `infra/stacks/notification-service/index.ts` used the configured Secrets Manager identifier as the FusionAuth audience value.

## Fix

Look up the configured `fusionauth_client_id` with `getSecretVersionOutput`. Set `AUDIENCE` to the resolved version’s `secretString` so the service receives the client ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
