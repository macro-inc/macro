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
source: enriched
---

# fix(marketing): keep pricing calculator controls readable

[#10869](https://github.com/macro-inc/macro/pull/10869), merged 2026-11-15.

## Symptom

Pricing calculator tool names and plan buttons overlapped when the page's sidebars left limited width.

## Root cause

The calculator rows and totals used layout assumptions that did not account for their actual container widths.

## Fix

Use container queries in `RoutePricing.css` and `savings-calculator.css`. Stack controls below their tool names when space is tight and size the totals panel from the available width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
