---
pr: 1181
title: "fix(email): Don't stall if init fails on signup"
date: 2026-01-26
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Don't stall if init fails on signup

[#1181](https://github.com/macro-inc/macro/pull/1181), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Previously if email link initialization failed on signup, the FE would freeze with a black screen and not let you use Macro. Updating it to gracefully fail if this does happen

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
