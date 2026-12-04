---
pr: 10719
title: "fix(desktop): open external links without navigating the app page"
date: 2026-11-13
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): open external links without navigating the app page

[#10719](https://github.com/macro-inc/macro/pull/10719), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

On desktop, `openExternalUrl` navigated the app's own page (`window.open(url, '_self')`) and relied on the native navigation hook to cancel it and open the system browser. Chromium runs the page's `beforeunload` handlers before that cancel, so clicking a link could disconnect an active call, or raise a leave-page prompt (unsaved canvas, PDF, booking, password edits) that left the window unclickable.

## Fix

- Desktop now requests a new window (`_blank`); the navigation plugin's `on_new_window` hook routes it to the system browser (same `External` dispatch, including the URL transform). The app page never navigates.
- iOS/Android, which have no new-window hook, keep the same-window navigation.
- Macro `/app` links are unchanged: the Tauri interceptor still routes them in-app first.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/url.test.ts`

## Prior art

_not recorded_
