---
pr: 3103
title: "Fix expanded email width bug"
date: 2026-05-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# Fix expanded email width bug

[#3103](https://github.com/macro-inc/macro/pull/3103), merged 2026-05-06.

## Symptom

Expanded emails could exceed their available width.

## Root cause

The inner row in `Root` in `core/component/Message.tsx` used a flex layout without allowing that row to shrink below its content width.

## Fix

The row adds `flex-1` and `min-w-0`. It can fill the available width and shrink when space is limited.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
