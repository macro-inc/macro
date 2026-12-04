---
pr: 10870
title: "fix(marketing): fit plan controls on compact phones"
date: 2026-11-15
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/pricing/savings-calculator.css"
severity: user-facing
source: enriched
---

# fix(marketing): fit plan controls on compact phones

[#10870](https://github.com/macro-inc/macro/pull/10870), merged 2026-11-15.

## Symptom

Long plan selectors overflowed a 220 px savings calculator row on compact phones.

## Root cause

The compact layout's margin and horizontal button padding took up too much width.

## Fix

Reduce the indent and horizontal padding in the compact rule in `apps/marketing/src/features/marketing/components/pricing/savings-calculator.css`. Long selectors have more room within the row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
