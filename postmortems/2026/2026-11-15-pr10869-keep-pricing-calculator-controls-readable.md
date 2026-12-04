---
pr: 10869
title: "fix(marketing): keep pricing calculator controls readable"
date: 2026-11-15
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/app/routes/RoutePricing.css"
  - "apps/marketing/src/features/marketing/components/pricing/savings-calculator.css"
severity: user-facing
source: backfilled
---

# fix(marketing): keep pricing calculator controls readable

[#10869](https://github.com/macro-inc/macro/pull/10869), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

The calculator's tool names and plan buttons overlap when the page sidebars leave limited horizontal space.

## Fix

Size the tool rows and totals panel from the space available to each. Move the plan buttons below the tool name when the full row cannot fit.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
