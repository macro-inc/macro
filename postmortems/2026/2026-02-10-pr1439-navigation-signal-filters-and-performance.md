---
pr: 1439
title: "fix(soup): navigation, signal filters, and performance improvements"
date: 2026-02-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/signal-filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/block-project/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(soup): navigation, signal filters, and performance improvements

[#1439](https://github.com/macro-inc/macro/pull/1439), merged 2026-02-10.

## Symptom

The J/K shortcuts could stop navigating Soup after opening a project from it.

## Root cause

The project Soup list used the same split hotkey scope as the source list, allowing its hotkeys to override the source bindings.

## Fix

`SoupViewList` accepts a scope override, and the project block uses a DOM hotkey scope. `signal-filters.ts` drops the recent-view requirement for chats, projects, and non-task documents. The list renders rows with `ListEntity`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
