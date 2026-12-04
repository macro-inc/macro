---
pr: 12940
title: "fix(onboarding): scroll the plan comparison sideways on phones"
date: 2026-12-02
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/onboarding/components/plan-comparison.tsx"
  - "apps/web/src/features/onboarding/core/plan-comparison.ts"
severity: user-facing
source: enriched
---

# fix(onboarding): scroll the plan comparison sideways on phones

[#12940](https://github.com/macro-inc/macro/pull/12940), merged 2026-12-02.

## Symptom

On phones, onboarding comparison prices and values ran together in four compressed columns.

## Root cause

The table was constrained to the viewport, and the mobile copy tried to compensate for the compressed cells.

## Fix

Put the comparison table in a horizontally scrolling container below the small breakpoint in `plan-comparison.tsx`. Keep full copy, a minimum table width, and one-line plan buttons.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12797](https://github.com/macro-inc/macro/pull/12797): Previously addressed wrapping in the same plan comparison buttons.
