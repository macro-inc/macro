---
pr: 12116
title: "fix(email): remember settled Mail searches without breaking leaving Mail"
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
  - "apps/web/tests/email-e2e/list-search.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): remember settled Mail searches without breaking leaving Mail

[#12116](https://github.com/macro-inc/macro/pull/12116), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

#12080 (remember a Mail search only once the person settles on it) was reverted in #12112 because leaving Mail stopped working. Pressing `g t`, picking a view from the breadcrumb menu, opening a folder or opening Settings changed the URL and title, but the next view never opened. The console logged `Split router could not commit a navigation TypeError: Cannot read properties of null (reading '1')`. Six email browser specs failed on it: `folders:92`, `journey-mail-day:33`, `list-help:73`, `list-views:399`, `ways-list1-tabs:220` and `ways-list2-tabs:50`.

A second failure has no spec on `main`, and the revert does not fix it. Back, while the keyboard is still in Mail's search field, stops the app on its error page with the same message. Bundles from before #12080 and with #12112 both crash this way.

This re-lands #12080 with a fix for both.

## Fix

When Mail is left, its header unmounts. `ListHeader`'s cleanup tells the view that its search field closed and lost focus (`onFocusChange(false)`), which reaches `createEmailSearchSuggestions().setFocused(false)`. Since #12080, leaving the field checks whether the list shows the search's own results (`hasResults`, which reads the list's data source). That read runs inside the teardown. Solid runs computations that are being disposed again, disposes their owner twice, and throws from `cleanNode`; the split router then fails the commit. With the field focused, leaving also saved the search inside the teardown. #12105 fixed the same kind of write for the field's registration.

```
navigation commit → dispose Mail → ListHeader onCleanup → setFocused(false)
  before: hasResults() reads the data source now  → owner disposed twice → commit fails
  after:  not focused → nothing; focused → read hasResults() in a microtask, after the teardown
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts`
- `apps/web/src/features/email-view/search/recent-searches.test.ts`
- `apps/web/src/features/email-view/views/mobile/email-search.test.tsx`
- `apps/web/tests/email-e2e/list-search.spec.ts`

## Prior art

_not recorded_
