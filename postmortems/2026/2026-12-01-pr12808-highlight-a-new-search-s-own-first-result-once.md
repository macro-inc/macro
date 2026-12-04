---
pr: 12808
title: "fix(search): highlight a new search's own first result once its rows land"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): highlight a new search's own first result once its rows land

[#12808](https://github.com/macro-inc/macro/pull/12808), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

In the desktop Search view, after a new search whose results have no Best Matches, the keyboard highlight stayed on the previous search's top item wherever that item landed in the new results. Searching `type:calendar` and then `type:calendar OR type:task` left the first event highlighted below the tasks. Enter (which leaves the field) and then Enter opened that event instead of the new top result.

While an operator-only search loads, the Search view keeps the last search's rows on screen. The effect that puts the focus on the first row when the search changes therefore lands on the old top row. When the new rows arrive, only a change to Best Matches put the focus back on the first row, and a search without Best Matches doesn't change them. The same gap existed before the first-row rule was added.

## Fix

- `soup-view/first-row-focus.ts`: `createFirstRowFocus` gains `regroupOn`, which holds the view's two triggers.
  - When Best Matches change, it puts the focus back on the first row, as before.
  - When the list goes from loading to settled, it does the same if another item now leads.
  - Both follow the existing rule: the focus moves only while it is still on the row the list placed it on and the keyboard isn't in the list, so a row the person arrowed to or pointed to keeps it.
  - It checks only as rows land, never on every change to the first row. Search's operator-only lists are live, so a row that rises to the top later (an edit, a new task) leaves the highlight and the scroll where they are.
- `soup-view/soup-view.tsx`: passes the first item row's id and a settled state. The settled state is the items source plus the search service and local search not loading, in the Search view only. Elsewhere it stays settled, so other lists behave as before.
- `docs/agent-guide/search.md`: the first-row paragraph names the new case.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts`

## Prior art

_not recorded_
