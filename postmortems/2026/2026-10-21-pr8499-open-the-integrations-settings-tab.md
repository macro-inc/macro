---
pr: 8499
title: "fix(home): open the integrations settings tab"
date: 2026-10-21
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeSetupPromotion.test.tsx"
  - "apps/web/src/features/home/components/HomeSetupPromotion.tsx"
severity: user-facing
source: backfilled
---

# fix(home): open the integrations settings tab

[#8499](https://github.com/macro-inc/macro/pull/8499), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The Home setup promotion still referenced the removed `Connections` settings tab, breaking web TypeScript checks.

## Fix

Open the existing `Connected` tab, which displays Integrations, and update the adjacent comment.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/HomeSetupPromotion.test.tsx`

## Prior art

_not recorded_
