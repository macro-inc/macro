---
pr: 3479
title: "fix(ui): remove tab transition"
date: 2026-05-21
area: "ui"
crates: []
paths:
  - "js/app/packages/core/component/TabsInset.tsx"
severity: user-facing
source: enriched
---

# fix(ui): remove tab transition

[#3479](https://github.com/macro-inc/macro/pull/3479), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removed the background, color, and shadow transition classes from tab triggers in `TabsInset.tsx`. The triggers apply their checked styles immediately.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
