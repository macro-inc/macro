---
pr: 5154
title: "fix(split-layout): focus Controller instead of Viewer Split on fresh load"
date: 2026-07-23
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): focus Controller instead of Viewer Split on fresh load

[#5154](https://github.com/macro-inc/macro/pull/5154), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes MACRO-2619: on a fresh load, focus could land in a Preview Pair's Viewer Split.

**Problem.** On refresh, the split focus tracker replays the layout's last `Insert` event and focuses that split's panel. When a Preview Pair is restored from the URL, the Viewer is typically the last URL split — so DOM focus was parked in the Viewer (and the focus→activate tracker could then re-activate it), even though `restorePreviewPair` had already returned activation to the Controller.

**Fix.** When the Insert-event focus target is a Preview Pair's Viewer, focus its Controller instead (`controllerOf(splitId) ?? splitId`). Fresh loads now come up with the Controller both active and focused; layouts without a Preview Pair behave as before.

**👀 Review commit-by-commit** — the file extraction makes the combined diff unreadable, so the branch is staged:
1. `refactor(split-layout): extract createSplitFocusTracker into its own module` — verbatim move of `getParentSplitId` + `createSplitFocusTracker` out of `SplitLayout.tsx` (only the `export` keyword is added), so the tracker is unit-testable without mounting the full split UI. No behavior change.
2. `fix(split-layout): focus Controller instead of Viewer Split on fresh load` — the actual fix: a one-hunk redirect in the Insert case, plus tests.
3. `fix(split-layout): clear pending focus-tracker timers on dispose` — review follow-up: cancel the debounced timers via `onCleanup`, plus a test.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts`

## Prior art

_not recorded_
