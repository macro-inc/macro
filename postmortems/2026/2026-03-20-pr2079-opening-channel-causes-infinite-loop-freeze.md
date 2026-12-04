---
pr: 2079
title: "fix(channel): opening channel causes infinite loop freeze"
date: 2026-03-20
area: "channel"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): opening channel causes infinite loop freeze

[#2079](https://github.com/macro-inc/macro/pull/2079), merged 2026-03-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Caused by some weird interaction with the solid-js `children` helper and our block system I think. The rendered blocks were ending up in a weird state. I removed the use of the helper for now in the feature flag util

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
