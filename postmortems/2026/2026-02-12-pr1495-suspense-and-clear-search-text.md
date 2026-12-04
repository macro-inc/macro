---
pr: 1495
title: "fix(soup): suspense and clear search text"
date: 2026-02-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): suspense and clear search text

[#1495](https://github.com/macro-inc/macro/pull/1495), merged 2026-02-12.

## Symptom

Search text could remain set when the user invoked a toolbar entity-type shortcut.

## Root cause

The shortcut in `soup-toolbar.tsx` changed the query filters without clearing the search text. `SoupView` mounted the toolbar directly.

## Fix

The toolbar clears the search text as part of the shortcut. `soup-view.tsx` also wraps `SoupToolbar` in a Suspense boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
