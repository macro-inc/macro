---
pr: 11260
title: "fix(desktop): show a load error for a never-loaded Chat list offline"
date: 2026-11-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/features/channels-view/queries.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): show a load error for a never-loaded Chat list offline

[#11260](https://github.com/macro-inc/macro/pull/11260), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/11253

## Fix

Offline, the Soup live query hides a network failure behind its local cache projection, which is empty when the channel list was never cached, so Chat showed "No conversations yet". The channel list source now reports the failed fetch (`fetchError`) when it has no rows to show, so the sidebar shows "Couldn’t load conversations" with Try again; cached rows still stay listed through a failure.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/fix-11253-chat/evidence/after/` (`output.log`, `report.json`, `summary.txt`): the same run shows "Couldn’t load conversations. Try again" for both sections at steps 12, 14 and 18; `/home/eric/state/factories/desktop-factory/log/fixes/fix-11253-chat/evidence/after-unit.log`: the channels-view suite passes.
- **Checks:** `just check`, `bunx vitest run src/features/channels-view` (303 passed, including 2 new tests in `queries.test.ts`: an empty list reports the failed fetch, and cached rows stay listed without an error), `tsc --noEmit` for apps/web (clean apart from one existing error in an unrelated email-compose test fixture).

## Prior art

_not recorded_
