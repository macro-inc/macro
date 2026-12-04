---
pr: 13069
title: "fix(search): say Trash and Spam are out of reach, and name a missing channel or label"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): say Trash and Spam are out of reach, and name a missing channel or label

[#13069](https://github.com/macro-inc/macro/pull/13069), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The Search view's empty state misled in two cases.

- **Trash and Spam.** `in:trash` and `in:spam` got the generic "Try a different query or broaden your filters". The search index never holds those folders, and the service matches nothing there on purpose. So the hint sent people looking for mail that search can't reach. Mail already says "Search doesn't reach Trash", with Open Trash.
- **`in:` without `#`.** `in:boatz` gave no hint, while `in:#boatz` said "No channel named “boatz”" and offered the closest channel. `in:` without `#` is a natural way to type a channel, and it also names Mail labels.

The no-results title quoted the search in straight quotes ("…"), while its descriptions use curly ones (“…”).

## Fix

- **`search-empty-state.tsx`:**
  - reads the folder with Mail's own `parseEmailSearch`;
  - renders Mail's copy through `t()`;
  - opens Mail with `openWithSplit` on Mail's tab search (`emailTabSearchUpdate`).

  `allowDuplicate` stays off and an open Mail split's handle is passed, with Shift too, so the router hands the tab to that split instead of opening a second one. The folder message shows only when `searchOperatorIndexes` of the read query includes email.
- **`search-unmatched.ts`** reads `channel-or-label` values (the reader's value for `in:` without `#`):
  - a value is missing when `lookup.channels`, `lookup.tags` and a new optional `lookup.labels` all name nothing, and tags aren't still loading;
  - `lookup.labels` is undefined while the labels load;
  - the fix picks the closest among channels and labels.
- **Labels** come from the existing `useEmailUserLabelsQuery`, matched by name, ignoring case: every label for the check, labels people made for the fix. It is enabled only while the field holds an `in:` without `#`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-unmatched.test.ts`
- `apps/web/src/features/next-soup/soup-view/empty-states.test.tsx`

## Prior art

_not recorded_
