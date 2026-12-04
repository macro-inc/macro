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
source: backfilled
---

# fix(email): keep Mail's empty search open while Shift+Tab reaches its tips button

[#12168](https://github.com/macro-inc/macro/pull/12168), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shift+Tab from Mail's empty search field closed it instead of reaching the search tips button beside the title. The search looked for its header through `[data-view-shell-header]`, but `ListHeader` renders in `ViewShell.TopBar` (`[data-view-shell-top-bar]`), so the lookup found nothing and any blur closed the field. It now matches the top bar, as `CalendarSearch` does, and the test renders the real `ListHeader` instead of a hand-built header, so it fails on the old selector.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`

## Prior art

_not recorded_
