---
pr: 12797
title: "fix(onboarding): fit plan comparison buttons on one line"
date: 2026-12-01
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/onboarding/components/plan-comparison.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): fit plan comparison buttons on one line

[#12797](https://github.com/macro-inc/macro/pull/12797), merged 2026-12-01.

## Symptom

Onboarding plan buttons could join the prefix and plan name without a space or wrap them in separate columns.

## Root cause

`plan-comparison.tsx` made the prefix and plan name separate flex items inside a narrow comparison section.

## Fix

The button puts both pieces in one inline span, and the comparison section is wider. Large layouts keep the label on one line, while phones show the plan name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
