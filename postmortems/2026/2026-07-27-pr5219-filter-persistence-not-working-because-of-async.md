---
pr: 5219
title: "fix(soup): filter persistence not working because of async flag"
date: 2026-07-27
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/use-soup-filter-persistence.ts"
  - "apps/web/src/features/settings/Admin.tsx"
severity: user-facing
source: enriched
---

# fix(soup): filter persistence not working because of async flag

[#5219](https://github.com/macro-inc/macro/pull/5219), merged 2026-07-27.

## Symptom

Unified list filters did not restore when the view initialized before its remote flag resolved.

## Root cause

`soup-view-context.tsx` depended on asynchronous flag state when setting initial filter values.

## Fix

The provider reads an on-device preference from `use-soup-filter-persistence.ts`. `settings/Admin.tsx` exposes a flag-gated toggle, and the provider can hydrate saved query-backed state when the preference turns on.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
