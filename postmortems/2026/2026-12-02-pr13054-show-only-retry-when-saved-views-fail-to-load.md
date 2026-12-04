---
pr: 13054
title: "fix(email): show only Retry when saved views fail to load"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/views/email-saved-views.test.tsx"
  - "apps/web/src/features/email-view/views/email-saved-views.tsx"
severity: user-facing
source: backfilled
---

# fix(email): show only Retry when saved views fail to load

[#13054](https://github.com/macro-inc/macro/pull/13054), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-59: Offline: Email Saved views shows the empty-state card and "Retry loading views" at the same time

## Fix

The Saved views section's `empty()` check ignored the list's error, so a failed load (offline) drew the "Your go-to views" empty card alongside Retry. It now also requires no error, leaving Retry as the single error state.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-59/evidence/after-unit-test.txt`: all 4 tests in `email-saved-views.test.tsx` pass, with only Retry shown on a load error
- **Checks:** `just check`, `bun run test src/features/email-view src/features/saved-views` (55 files, 603 tests pass)

## Prior art

_not recorded_
