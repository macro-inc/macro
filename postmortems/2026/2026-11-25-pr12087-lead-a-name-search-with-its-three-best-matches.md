---
pr: 12087
title: "fix(search): lead a name search with its three best matches"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/search-more-chats.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-more-chats.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): lead a name search with its three best matches

[#12087](https://github.com/macro-inc/macro/pull/12087), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Searching a person's first name in the Search view put every local name match at the top under "Featured Results": the person's DMs, every group chat they're in (unnamed group chats are named after their members), and channels whose names only contain the letters. With a few dozen chats, that filled the screen before any document, task, mail or message. Featured Results took every chat and channel name match with no limit; only other kinds of name match were capped at three.

The server's search finds chats too now, but it orders every result by last update alone, so dropping the top block would bury the person and their DM under newer mail that merely contains the name.

## Fix

`rankBestMatches` (in `featured-search-results.ts`) ranks the local name matches the Search view already has. It only ranks the ones the view's filters still list, and uses the debounced text those matches were found with (the shared search state now exposes it as `localSearchText`). Nothing new is fetched and no query changes. `featureSearchResults` takes the folded ids, which it removes from the list, and the leading ids, which it places after the featured rows. The Search view's context applies this rule only to the `search` list view. The row takes its inset from the same `--soup-row-*` geometry as the date group headers. The list's Enter hotkey skips it, as it already skips the reminder buttons, so the row keeps Enter for itself.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts`
- `apps/web/src/features/next-soup/soup-view/search-more-chats.test.tsx`

## Prior art

_not recorded_
