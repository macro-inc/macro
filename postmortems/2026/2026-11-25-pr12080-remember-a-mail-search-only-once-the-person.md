---
pr: 12080
title: "fix(email): remember a Mail search only once the person settles on it"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/recent-searches.test.ts"
  - "apps/web/src/features/email-view/search/recent-searches.ts"
  - "apps/web/src/features/email-view/views/mobile/email-search.test.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-search.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): remember a Mail search only once the person settles on it

[#12080](https://github.com/macro-inc/macro/pull/12080), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Mail's recent searches filled up with pieces of words typed on the way to an operator (`ne`, `bef`, `befo`), pushing the searches people meant out of the list. Any blur of the search field saved what it held: leaving before the search answered, another window or app taking the focus, a word half-typed toward `before:`, a closing or unmounting field. Nothing dropped an older entry that a later search started with.

## Fix

A search is remembered, with its `in:` filter, once the person settles on it:

- Enter in the field, and the phone's Search key, even before the results arrive.
- Picking a recent search, which also moves it to the top.
- Opening a thread from the list (a row, the cursor beside the reading pane, the reader's next and previous) that is one of the search's own results, not a row kept on screen, dimmed, from the search before. A link, a notification or Back opening a thread does not count.
- Leaving the field with the search's own results on screen, while the page still has focus.

Leaving does not remember the search when its last word is one the field offers to finish as an operator's name (`bef` with `before:` listed); Enter or opening a result still does. An operator still being typed (`before:2026/1`, `is:un`) is left out of what is remembered, as before.

Saving a search drops the earlier ones it starts with (`budg` once `budget` is saved), and the stored list is read the same way, so fragments already saved go once a search that starts with them is saved after them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts`
- `apps/web/src/features/email-view/search/recent-searches.test.ts`
- `apps/web/src/features/email-view/views/mobile/email-search.test.tsx`

## Prior art

_not recorded_
