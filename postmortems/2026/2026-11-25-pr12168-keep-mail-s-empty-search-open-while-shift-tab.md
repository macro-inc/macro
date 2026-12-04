---
pr: 12168
title: "fix(email): keep Mail's empty search open while Shift+Tab reaches its tips button"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
severity: user-facing
source: enriched
---

# fix(email): keep Mail's empty search open while Shift+Tab reaches its tips button

[#12168](https://github.com/macro-inc/macro/pull/12168), merged 2026-11-25.

## Symptom

Shift+Tab from Mail's empty search closed the field before focus could reach Search tips.

## Root cause

`ListHeaderSearch` looked for `data-view-shell-header`, but the actual header provides `data-view-shell-top-bar`.

## Fix

The blur handler in `ListHeader.tsx` checks the actual top-bar ancestor. Focus can leave the search input for another control inside that bar.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ListHeader.test.tsx` renders the real header and covers focus moving to Search tips.

## Prior art

None found.
