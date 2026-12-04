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
source: backfilled
---

# fix(marketing): fit plan controls on compact phones

[#10870](https://github.com/macro-inc/macro/pull/10870), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

The longest plan selectors extend beyond a 220px calculator row on compact phones.

## Fix

Reduce the selector indent and horizontal button padding in the existing compact layout.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
