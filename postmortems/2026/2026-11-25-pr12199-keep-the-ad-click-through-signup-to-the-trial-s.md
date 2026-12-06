---
pr: 12199
title: "fix(analytics): keep the ad click through signup to the trial's Purchase"
date: 2026-11-25
area: "analytics"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/app/utils/utilBaseUrl.ts"
  - "apps/marketing/src/app/utils/utilCta.tsx"
  - "apps/web/src/lib/analytics/metaClickIds.test.ts"
  - "apps/web/src/lib/analytics/metaClickIds.ts"
  - "apps/web/src/lib/service-clients/service-stripe/client.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(analytics): keep the ad click through signup to the trial's Purchase

[#12199](https://github.com/macro-inc/macro/pull/12199), merged 2026-11-25.

## Symptom

A trial checkout could omit the ad click ID when a user entered through an in-app browser handoff or the attribution script had not set its cookie.

## Root cause

The checkout path only read the existing click cookie and never saved the ID from the landing URL.

## Fix

Capture and validate the landing click ID early in `Root.tsx` using `metaClickIds.ts`, preserving the existing timestamp for the same click. Use the shared signup and checkout reader.

## How it was found

_not recorded_

## Prevention

`metaClickIds.test.ts` covers retaining a landing click that the pixel never saw.

## Prior art

None found.
