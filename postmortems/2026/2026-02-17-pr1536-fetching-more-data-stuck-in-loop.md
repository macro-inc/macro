---
pr: 1536
title: "fix(soup): fetching more data stuck in loop"
date: 2026-02-17
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/use-element-item-count.ts"
severity: user-facing
source: enriched
---

# fix(soup): fetching more data stuck in loop

[#1536](https://github.com/macro-inc/macro/pull/1536), merged 2026-02-17.

## Symptom

Soup could get stuck fetching more pages when the filtered rows did not fill the viewport.

## Root cause

`SoupViewList` in `js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` retriggered fetching from an effect that compared filtered row count with estimated viewport capacity.

## Fix

`SoupViewList` requests more data when the row at 80 percent of the list is rendered. It removes the viewport-size effect and deletes the unused `use-element-item-count.ts` hook.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
