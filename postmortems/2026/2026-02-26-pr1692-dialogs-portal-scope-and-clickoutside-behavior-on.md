---
pr: 1692
title: "fix[dialogs]: portal-scope and clickoutside behavior on dialogs"
date: 2026-02-26
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/core/component/DialogWrapper.tsx"
severity: user-facing
source: enriched
---

# fix[dialogs]: portal-scope and clickoutside behavior on dialogs

[#1692](https://github.com/macro-inc/macro/pull/1692), merged 2026-02-26.

## Symptom

_not recorded_

## Root cause

`DialogWrapper` placed the dialog content inside a clipping wrapper and left the outer
element without portal scope. `PopoverSplitModal` also attached its own outside-click
handler.

## Fix

`js/app/packages/core/component/DialogWrapper.tsx` makes the outer element
`Dialog.Content` and applies `portal-scope` there.
`js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx` removes
the extra overlay and outside-click handler so the dialog handles dismissal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#728](https://github.com/macro-inc/macro/pull/728): Also restores portal scope for popovers opened inside dialogs.
