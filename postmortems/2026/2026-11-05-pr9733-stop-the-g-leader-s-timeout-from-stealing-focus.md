---
pr: 9733
title: "fix(hotkeys): stop the g leader's timeout from stealing focus"
date: 2026-11-05
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-leader.test.tsx"
  - "apps/web/src/components/app/app-sidebar/go-to-leader.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.test.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
severity: user-facing
source: backfilled
---

# fix(hotkeys): stop the g leader's timeout from stealing focus

[#9733](https://github.com/macro-inc/macro/pull/9733), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Pressing `g` schedules a reset two seconds later. That reset leaves the GoTo scope, and leaving it focuses the nearest hotkey scope element. A destination key cancelled the reset only after the key hints had appeared (200 ms). So a fast `g a` left it armed. Two seconds later it refocused the split and blurred the Agents composer the user was already typing in. The rest of the typing then ran global hotkeys; in the repro it opened Search.

## Fix

- Moved the `g` leader (its timers, interceptor and reset) out of `GoToHotkeys` into `useGoToLeader` (`app-sidebar/go-to-leader.ts`).
- When a destination fires, `leave()` now cancels both pending timers, whether or not the hints were showing yet.
- The timeout now leaves the scope only if the GoTo scope is still active. A view's own letters (Email's `g s`) can't refocus anything either.
- Tests drive real key events through the hotkey root. A fast `g a` followed by a late composer focus keeps focus past the timeout; the hints-shown path keeps it too; and a lone `g` still leaves the scope.

Phone: unchanged. The `g` leader is keyboard-only, and nothing on touch changed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/app-sidebar/go-to-leader.test.tsx`
- `apps/web/src/components/app/sidebar-next/list-nav.test.tsx`

## Prior art

_not recorded_
