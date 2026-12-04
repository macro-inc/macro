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
source: enriched
---

# fix(marketing): align nested demo frame corners

[#10831](https://github.com/macro-inc/macro/pull/10831), merged 2026-11-14.

## Symptom

The glass rim around several demos appeared wider at the corners, including at mobile sizes.

## Root cause

Outer and inner frames used independent radii, so responsive changes could leave their corners misaligned.

## Fix

The marketing demo uses a shared inner frame radius and computes the surrounding radius by adding the inset. Standalone CSS illustrations expose their own responsive radius to the surround.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
