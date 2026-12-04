---
pr: 12776
title: "fix(search): read channel names from the server while the directory loads"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "apps/web/src/lib/queries/auth/account-scope.ts"
  - "apps/web/src/lib/queries/channel/joined-names.ts"
  - "apps/web/src/lib/queries/channel/keys.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): read channel names from the server while the directory loads

[#12776](https://github.com/macro-inc/macro/pull/12776), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `queries/channel/joined-names.ts` is a query keyed by account (`channelKeys.joinedNames`, added to the keys login resets). It runs the directory's walk of the joined channels (`walkCurrentJoinedChannels`) and keeps only `{id, name}`.
- It runs only after a name misses while the directory loads and the account is known. Every lookup of the account shares it, it lasts only while a Search asks (`gcTime: 0`), and it is reset when the directory completes, so a later stretch of loading reads afresh.
- The lookup maps names once per answer from the unwrapped data, so lookups don't walk the store per keystroke.
- A failed read keeps today's wait for the directory and isn't retried in a loop. It is read again when a reader asks anew: another Search, or coming back online.
- Span `search.channel_names.read` records the count, an error, or a cancellation (the directory loaded, the Search closed, a login).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts`
- `apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.tsx`

## Prior art

_not recorded_
