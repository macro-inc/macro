---
pr: 13058
title: "fix(split-layout): focus the split a shift-click reuses"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts"
  - "apps/web/src/components/app/split-layout/focus-browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(split-layout): focus the split a shift-click reuses

[#13058](https://github.com/macro-inc/macro/pull/13058), merged 2026-12-02.

## Symptom

Shift-clicking an entity already open in another split could activate that split while leaving keyboard focus in the source list.

## Root cause

The reuse branches in `layoutManager.ts` activated the existing view without restoring focus. For mousedown opens, browser focus could also land on the clicked row after the handler returned.

## Fix

`layoutManager.ts` uses `bringForward` to activate the existing view and dispatch `ReturnFocus` after the initiating event. The split focus tracker can then focus the destination's last element or its panel.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx` and `focus-browser-test/split-focus.browser.e2e.ts` cover reuse focus for click and press opens.

## Prior art

- [#11991](https://github.com/macro-inc/macro/pull/11991): Earlier fix for focusing an existing Shift-click target split.
