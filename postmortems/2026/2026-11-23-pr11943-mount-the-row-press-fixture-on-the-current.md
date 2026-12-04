---
pr: 11943
title: "fix(mobile): mount the row press fixture on the current providers"
date: 2026-11-23
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/browser-test/row-press.tsx"
severity: internal
source: backfilled
---

# fix(mobile): mount the row press fixture on the current providers

[#11943](https://github.com/macro-inc/macro/pull/11943), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Main's `Web App / Typecheck` fails with TS2305. The cause is `apps/web/src/components/app/mobile/browser-test/row-press.tsx`, added by #11493: it still imports `ChannelsContextProvider`, which #11829 removed. Every PR that runs web CI fails its CI gate as a result.

The same fixture had a second break: it never mounted `ProjectsProvider`. The project rows have read that context since #11713, so every tablet case in `row-press.browser.e2e.ts` timed out on `ProjectsProvider is required`.

## Fix

- Mount the fixture on `ChannelDirectoryProvider` with an empty `staticChannelDirectory`, as #11893 did for `agents-view/browser-test/new-conversation.tsx`. Only `InboxListEntity` reads the directory, and only for channel threads, which the fixture doesn't render.
- Mount it on a `ProjectsProvider` stub, shaped like the tasks-header fixture's stub. The rows read only `startDatesEnabled`. It is left unset, so they show the due date alone.
- No other file imports `ChannelsContextProvider`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/browser-test/row-press.tsx`

## Prior art

_not recorded_
