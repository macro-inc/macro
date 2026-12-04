---
pr: 13071
title: "fix(desktop): keep Home's last feed when its refresh fails offline"
date: 2026-12-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/work-feed/home-work-feed.test.ts"
  - "apps/web/src/features/home/work-feed/home-work-feed.ts"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/runner.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep Home's last feed when its refresh fails offline

[#13071](https://github.com/macro-inc/macro/pull/13071), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-60: Offline: Home sidebar shows "Home couldn't be loaded" instead of the last loaded content

## Fix

Home's work feed source reported its load error whenever the feed had no rows, even when a page (an empty one) had loaded, so going offline replaced the empty feed and tutorial with the error. It now reports the error only when no page ever loaded, and otherwise keeps the loaded feed with the existing "Home could not be refreshed" warning and Retry.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-60/evidence/after-native-e2e.log`: `native:e2e` exits 0 with "PASS: offline Home keeps its last feed" and "PASS: offline reload keeps Home's last feed". For both evidence runs the Calendar header-width check, which fails on main at 440px and below before the suite reaches Home, was temporarily made to log instead of throw (`evidence-only-header-skip.patch`; not committed). The harness also stopped earlier on main because its fixture did not serve `/calendar/time-zone`; the second commit adds that fixture.
- **Checks:** `just check`; `bunx vitest run src/features/home` (the new `home-work-feed.test.ts` passes; `home-query.test.ts` fails identically without this change); `native:e2e:fixtures` (its one failure, the matrix backfill selection test, also fails without this change); `tsc -p tests/native/tsconfig.json` (only the existing `developmentProxy.ts` error)

## Prior art

_not recorded_
