---
pr: 2487
title: "fix: generated notification types"
date: 2026-04-09
area: "repo"
crates: []
paths:
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOf.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfCreatedAt.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfUpdatedAt.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-notification/generated/zod.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
severity: user-facing
source: enriched
---

# fix: generated notification types

[#2487](https://github.com/macro-inc/macro/pull/2487), merged 2026-04-09.

## Symptom

_not recorded_

## Root cause

`ConnGatewayInnerNotifValueAllOf` generated optional wrapper types for `created_at` and `updated_at`.

## Fix

The notification client's `openapi.json` and generated types declare the timestamps as required strings. The generated schema exports and Zod response validators are updated to match.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
