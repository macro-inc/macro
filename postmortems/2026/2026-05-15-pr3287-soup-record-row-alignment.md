---
pr: 3287
title: "fix(call): soup record row alignment"
date: 2026-05-15
area: "call"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(call): soup record row alignment

[#3287](https://github.com/macro-inc/macro/pull/3287), merged 2026-05-15.

## Symptom

Call recording rows in the wide soup layout did not align consistently.

## Root cause

`WideLayout` gave the Call Again button and participant stack no fixed-width slots.

## Fix

Reserve right-aligned, nonshrinking space for both controls in `wide-layout.tsx`. Keep the Call Again slot even when the active-call condition hides the button.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
