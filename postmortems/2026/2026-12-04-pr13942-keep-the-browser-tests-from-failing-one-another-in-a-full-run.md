---
pr: 13942
title: "fix(teammate): keep the browser tests from failing one another in a full run"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/browser/test/chromium.test.ts"
  - "postmortems/2026/2026-12-04-pr13942-keep-the-browser-tests-from-failing-one-another-in-a-full-run.md"
severity: internal
source: written
---

# fix(teammate): keep the browser tests from failing one another in a full run

[#13942](https://github.com/macro-inc/macro/pull/13942), merged 2026-12-04.

## Symptom

`chromium.test.ts` run whole on a busy machine failed three tests (a screen capture, two dialog tests), and later ones with them; each passed alone.

## Root cause

All in the test, not the session code. The fake screen screenshotted a tab another window covered, which draws no frame, so the capture timed out; that test then left its CDP connection open, and Playwright auto-dismisses dialogs on every page of an open connection with no dialog listener, so later dialogs vanished. The dialog-elsewhere test found its tab by a URL an earlier test's tab still showed. The sandboxed-script test takes about 35 s under load, past the suite's 30 s, and Bun kills a timed-out test's child processes, which is the shared Chromium.

## Fix

The fake screen brings its tab to the front first; the screen tests close their connections in `finally`; the dialog test opens a URL no other tab has; the sandboxed-script test gets 120 s.

## How it was found

Verifying the merged audit fixes: the file failed in order but passed test by test; bisecting and logging each tab's URL and visibility at capture time.

## Prevention

The file passes 3 of 3 runs in order with the package's timeout. Lesson for these tests: close every extra CDP connection in `finally`, find tabs by a unique URL, and give slow tests their own timeout, since one timeout takes the shared Chromium down.

## Prior art

None found.
