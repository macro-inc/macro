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
source: enriched
---

# fix(notices): a press on a notice's text no longer takes the keyboard

[#13152](https://github.com/macro-inc/macro/pull/13152), merged 2026-12-02.

## Symptom

Pressing notice text could interrupt the current view's shortcuts and pause every toast timer.

## Root cause

The notice was focusable, so a pointer press on its text moved focus to it.

## Fix

`Toast.tsx` uses `keepKeyboardOnNoticePress` to prevent text presses from moving focus. Interactive controls and content that opts into text selection keep their behavior.

## How it was found

_not recorded_

## Prevention

`notice-text.browser.e2e.ts` and `Toast.test.tsx` cover pointer presses and focus handling.

## Prior art

None found.
