---
pr: 12423
title: "fix(desktop): let focused Mail list buttons answer Enter"
date: 2026-11-29
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-list-activation.test.ts"
  - "apps/web/src/features/email-view/email-list-activation.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): let focused Mail list buttons answer Enter

[#12423](https://github.com/macro-inc/macro/pull/12423), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-52: Enter on a focused Email list header button opens the highlighted thread instead of activating the button

## Fix

The Mail list's Enter (Open item) hotkey skipped only reminder action buttons, so Enter on a focused header button (Filter, New email, Search) or a row's Archive opened the highlighted thread. It now skips any focused button or link except a row's selection checkbox (which toggles on Space and keeps focus after a click), as the Notifications and Agents lists do, with the predicate moved to `email-list-activation.ts` and unit-tested.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `log/fixes/df-52/evidence/after/cmd/001.out.json` and `002.out.json` (same probes, same binary): Enter on New email opens `#/mail/new`, Enter on Archive sends the archive mutation and stays on the list, Enter on Filter email reopens the filter menu. Unit test `after-unit-test.log`: 6 of 6 pass (includes Enter from a focused row checkbox still opening the thread).
- **Checks:** `just check`, `bun type-check` (apps/web), `vitest run src/features/email-view src/components/list` (588 pass)

## Prior art

_not recorded_
