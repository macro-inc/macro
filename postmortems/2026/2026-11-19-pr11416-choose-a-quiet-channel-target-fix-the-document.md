---
pr: 11416
title: "fix(android-benchmark): choose a quiet channel target, fix the document prepare, measure readiness honestly"
date: 2026-11-19
area: "android-benchmark"
crates:
  - "web"
paths:
  - "apps/web/scripts/android-benchmark/README.md"
  - "apps/web/scripts/android-benchmark/compare.ts"
  - "apps/web/scripts/android-benchmark/comparison.test.ts"
  - "apps/web/scripts/android-benchmark/comparison.ts"
  - "apps/web/scripts/android-benchmark/harness.ts"
  - "apps/web/scripts/android-benchmark/measure.ts"
  - "apps/web/scripts/android-benchmark/run.ts"
  - "apps/web/scripts/android-benchmark/scenarios.ts"
  - "apps/web/scripts/android-benchmark/session.ts"
  - "apps/web/scripts/android-benchmark/targets.test.ts"
  - "apps/web/scripts/android-benchmark/targets.ts"
  - "apps/web/scripts/android-benchmark/visual.ts"
  - "docs/development/android.md"
severity: user-facing
source: backfilled
---

# fix(android-benchmark): choose a quiet channel target, fix the document prepare, measure readiness honestly

[#11416](https://github.com/macro-inc/macro/pull/11416), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

The Android benchmark harness (`apps/web/scripts/android-benchmark`) kept losing measurements, in three ways ([MACRO-5852](https://macro.com/app/task/01a1eb6e-e4bc-75f7-a837-7992a161f903)):

- **Channel target.** It opened one fixed channel and, correctly, refused a row that showed unread, because opening it would mark it read on a real account. Active channels turn unread within hours, and only the rows the virtual Chat list rendered without scrolling (about 22) could be picked. So channel steps failed for hours at a time.
- **Document scenario.** On phones, Shared with me moved into the Files sidebar. The prepare step could not find its tap target, and every document step then failed one by one.
- **Misleading readiness.** The first dock switch after a launch could join the boot `view.app` flow, so its `navigation` span ended early and reported about a third of the switch. `view.notifications` counted as ready at its skeleton, while its rows arrived later.

## Fix

- **Channel candidates** (`targets.ts`, `harness.ts` `prepare`): the targets file takes an ordered `channels` list, and a file with a single `channel` keeps working. Each iteration opens the first candidate that is in the list and shows no unread, and skips the others with a warning.
- **Scrolling to rows** (`scenarios.ts` `row()`): rows are found by scrolling the virtual list from the top until the title renders. Any scroll stays out of the timed interval. The step waits for the list to stop loading (`aria-busy`) and its height to hold, then finds the row again before the tap.
- **Tap guard** (`session.ts` `guardTap`): the page drops the touch, and the events after it, unless it lands inside the row the harness found and that row still shows no unread. This covers a list that moves between finding the row and the touch.
- **Recording the target:** samples record the item they opened or left by position and an 8-hex id hash, never by name. The summary has a `target` column and splits rows by target, warning when one run used more than one.
- **`compare.ts`** (with `comparison.ts`): compares two results files step by step and warns when a step's targets differ or a file predates target records.
- **Document prepare:** taps Files › Show sidebar › Shared with me. Prepare checks the route and finds every target before the scenario's first step.
- **Stopping the run:** a scenario that cannot prepare before it has measured anything stops the run with exit 1. A moment when every channel candidate shows unread only skips that iteration.
- **Boot flow wait** (`waitForBootFlow`): each launch waits for the boot `view.app` span before the first timed step. `boots` in the results lists when it ended for each launch.
- **Notifications readiness:** `view.notifications` is ready when its first `[data-notification-row]` is painted. A page-side watcher, armed by the tap's `pointerdown`, checks in animation frames after DOM changes and records the frame after, matching the spans' paint opportunity. Samples carry `contentMs`.
- **Docs:** README and `docs/development/android.md` updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/android-benchmark/comparison.test.ts`
- `apps/web/scripts/android-benchmark/targets.test.ts`

## Prior art

_not recorded_
