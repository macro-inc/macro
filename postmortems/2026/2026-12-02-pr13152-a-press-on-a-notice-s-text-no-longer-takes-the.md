---
pr: 13152
title: "fix(notices): a press on a notice's text no longer takes the keyboard"
date: 2026-12-02
area: "notices"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/browser-test/notice-text.browser.e2e.ts"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/component/Toast/notice-press-focus.ts"
severity: user-facing
source: backfilled
---

# fix(notices): a press on a notice's text no longer takes the keyboard

[#13152](https://github.com/macro-inc/macro/pull/13152), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A notice is focusable so the keyboard can reach it, so a press on its text put the keyboard on the notice: the view's keys stopped, and the toast region held every notice's timer until focus left. The notice now cancels a press of any button on itself, wherever it is released, as its × and Dismiss already do, unless the press is on one of its controls or on content that opts into text selection; Kobalte and the app's base styles make notice text unselectable otherwise, so nothing relied on the press focusing it, and a notice reached from the keyboard keeps working.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/browser-test/notice-text.browser.e2e.ts`
- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_
