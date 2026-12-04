---
pr: 13329
title: "fix(email): show the selection on designed emails in the reading pane"
date: 2026-12-03
area: "email"
crates:
  - "email-renderer"
paths:
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/renderer.ts"
  - "packages/email-renderer/tests/rendering.pw.ts"
severity: user-facing
source: backfilled
---

# fix(email): show the selection on designed emails in the reading pane

[#13329](https://github.com/macro-inc/macro/pull/13329), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Designed emails render on the email renderer's white panel, but their content inherited the host page's text-selection tint through CSS highlight inheritance. The app's tint follows its theme: in the dark theme it is a faint white, so selected text on the white panel looked unselected (drag, double-click and copy still worked underneath), and in the light theme it vanished on a sender's dark sections such as headers. The white panel now gives its content the system selection colors (`Highlight` / `HighlightText`), as a page without its own tint shows, while theme-adapted bodies keep the app tint.

This covers the macOS desktop app too, which renders with Chromium (CEF). Safari has no highlight inheritance, so the tint never reached the email there and it already showed the system colors.

| | Before | After |
| --- | --- | --- |
| Dark theme |  |  |
| Light theme |  |  |
| Phone, dark | |  |

The email end-to-end suites dispatched on this branch fail only where `main`'s recent runs fail too (Trash and Done undo, the drafts list, the phone composer, search and coverage); the three other tests that failed once here passed on retry.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/email-renderer/tests/rendering.pw.ts`

## Prior art

_not recorded_
