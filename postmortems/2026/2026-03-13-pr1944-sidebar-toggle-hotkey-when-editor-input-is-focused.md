---
pr: 1944
title: "Fix sidebar toggle hotkey when editor input is focused"
date: 2026-03-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.test.ts"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: backfilled
---

# Fix sidebar toggle hotkey when editor input is focused

[#1944](https://github.com/macro-inc/macro/pull/1944), merged 2026-03-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Added a targeted unit test file `packages/app/component/app-sidebar/sidebar.test.ts` and attempted to run it with `bun run test -- packages/app/component/app-sidebar/sidebar.test.ts -c packages/app`, but the run failed in this environment due to dependency resolution (`vitest` fetch returned a 403 from the npm registry), so tests were not executed here.
- Static inspection and localized manual verification of the registration code confirmed the `runWithInputFocused` flag is set and the toggle handler calls `onOpenChange(isSlim())` as intended.

------
[Codex Task](https://chatgpt.com/codex/tasks/task_e_69b44518abf88324a061ef80f07ad79a)

## Prior art

_not recorded_
