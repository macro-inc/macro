---
pr: 2946
title: "fix(soup): only allow marking supported entities as done"
date: 2026-04-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/app/component/next-soup/actions/use-entity-action-hotkeys.ts"
  - "js/app/packages/app/component/next-soup/soup-view/SoupEntityActionDrawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/create-soup-entity-actions.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-actions-menu.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): only allow marking supported entities as done

[#2946](https://github.com/macro-inc/macro/pull/2946), merged 2026-04-29.

## Symptom

Users could invoke Mark Done from list views that did not support it.

## Root cause

The mark-done action and its entry points lacked a shared eligibility check for the active view and tab.

## Fix

`make-mark-done-action.ts` allowlists Inbox Signal and the Important, All, and Noise mail tabs. The hotkey, menu, and mobile drawer use the same view restriction.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
