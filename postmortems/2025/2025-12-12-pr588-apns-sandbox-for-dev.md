---
pr: 588
title: "fix(iac): APNS_SANDBOX for dev"
date: 2025-12-12
area: "iac"
crates: []
paths:
  - "infra/stacks/notification-service/Pulumi.dev.yaml"
  - "infra/stacks/notification-service/index.ts"
severity: internal
source: enriched
---

# fix(iac): APNS_SANDBOX for dev

[#588](https://github.com/macro-inc/macro/pull/588), merged 2025-12-12.

## Symptom

The development notification stack targeted the production APNS platform.

## Root cause

`notification-service/index.ts` hard-coded `APNS` when constructing the SNS platform application.

## Fix

Select `APNS_SANDBOX` for nonproduction stacks and `APNS` for production. Update the development bundle ID and encrypted credential configuration in `Pulumi.dev.yaml`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
