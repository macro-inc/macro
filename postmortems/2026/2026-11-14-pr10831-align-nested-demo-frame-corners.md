---
pr: 10831
title: "fix(marketing): align nested demo frame corners"
date: 2026-11-14
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/features/marketing/components/benefits/benefit-page.css"
  - "apps/marketing/src/features/marketing/components/booking-link-stories.css"
  - "apps/marketing/src/features/marketing/components/calendar-stories.css"
  - "apps/marketing/src/features/marketing/components/demo-glass.css"
  - "apps/marketing/src/features/marketing/components/feature-demo-art.css"
  - "apps/marketing/src/features/marketing/components/forms/form-stories.css"
severity: user-facing
source: backfilled
---

# fix(marketing): align nested demo frame corners

[#10831](https://github.com/macro-inc/macro/pull/10831), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

The email and pipeline demos had a 12px glass rim that widened visibly at the corners. Other illustrations had the same mismatch when their inner radius changed on mobile.

## Fix

Derive the surround radius from the inner window radius plus the inset. Apply the shared geometry to custom app windows and use each standalone illustration’s responsive radius for its surround.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
