---
pr: 2717
title: "fix(favicon): make favicon badge a0 instead of a1"
date: 2026-04-21
area: "favicon"
crates: []
paths:
  - "js/app/packages/app/component/ReactiveFavicon.tsx"
severity: user-facing
source: enriched
---

# fix(favicon): make favicon badge a0 instead of a1

[#2717](https://github.com/macro-inc/macro/pull/2717), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ReactiveFavicon.tsx` now reads the unread badge color from theme token `a0`. Previously it read `a1`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
