---
pr: 13117
title: "fix(split-layout): let only focus the person moves take activation"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(split-layout): let only focus the person moves take activation

[#13117](https://github.com/macro-inc/macro/pull/13117), merged 2026-12-02.

## Symptom

After Shift-click opened a split, the original split could become active while focus was in the new one.

## Root cause

The focus tracker used elapsed time alone and could interpret a list rerender's focus restoration as a new user activation.

## Fix

Record recent pointer and keyboard input in `splitFocusTracker.ts`. Require input after the latest activation before late focus can change the active split.

## How it was found

A development focus trace showed a list rerender moving focus after the new split activated.

## Prevention

Cover activation order in `splitFocusTracker-order.test.ts` and reuse focus in `reuse-focus.test.tsx`.

## Prior art

- [#13093](https://github.com/macro-inc/macro/pull/13093): introduced the timing guard for focus after new split activation.
