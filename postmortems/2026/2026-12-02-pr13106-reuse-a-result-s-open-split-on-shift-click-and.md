---
pr: 13106
title: "fix(search): reuse a result's open split on Shift-click and Shift+Enter"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): reuse a result's open split on Shift-click and Shift+Enter

[#13106](https://github.com/macro-inc/macro/pull/13106), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

In the Search view, Shift-click or Shift+Enter on a result already open in another split opened a second copy. A plain click or Enter reuses that split. Hosted details (a Drive document on desktop, a call, a review) opened with `allowDuplicate` in a new split beside the one showing them. `findOpenView` can't help: a host view such as Drive registers the documents it shows without a split owner.

## Fix

- `SplitManager.paneShowing(content, exclude?)`: the split holding the content's route claim (`claimOf` + `router.claims.holderOf`), outside `exclude`. This covers a hosted detail and a preview inside a split.
- `openEntity`: with Shift, when `paneShowing` finds a split outside the one the open starts from, the result opens from the list's split with `preferNewSplit: false`, `allowDuplicate: false`, and the hit as its search (`{}` without one, so it goes through the router). The router's claim then yields to that split (`yieldTo`): it keeps its route, carries the search and activates it.
- `OpenWithSplitOptions.focusShownPane`, which only this Shift open sets: on an `activated` outcome, `openThroughRouter` dispatches `ReturnFocus` after the event (`returnFocusAfterOpen`), as `bringForward` does for a reused view, so the clicked row doesn't take the keyboard back. Other router opens that bring up an existing pane keep today's focus; making that the rule everywhere is left to its own change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
