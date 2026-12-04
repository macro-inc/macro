---
pr: 13140
title: "fix(notices): keep the keyboard where it was when a notice is closed"
date: 2026-12-02
area: "notices"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
severity: user-facing
source: backfilled
---

# fix(notices): keep the keyboard where it was when a notice is closed

[#13140](https://github.com/macro-inc/macro/pull/13140), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Closing a notice with its × or Dismiss button moved the keyboard onto that button, which then went away with the notice, so arrow keys and shortcuts did nothing until the next click (in Safari and the macOS app, the notice itself took the keyboard). Both shared close controls in `Toast.tsx` now cancel their mousedown, as the mark-done notice's Undo already does, so a click leaves the keyboard where it was; Tab still reaches them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_
