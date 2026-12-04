---
pr: 12765
title: "fix(search): show loading, not No results, while an operator's names load"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.test.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/tag-filter-state.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): show loading, not No results, while an operator's names load

[#12765](https://github.com/macro-inc/macro/pull/12765), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

An operator with no word (`in:#launch`, `tag:finance`, `inbox:ana@example.com`) lists through the Search view's own feed, using names the app has loaded: tags, the Quick Access channel and DM list, and mail accounts. While those were still loading, a name reached none of them. The operators then matched nothing, and the view said "No results" for a channel, tag or inbox that exists. On a fresh open the names load in a few seconds. On a slow network, a big account, or a channel list that retries, the wrong "No results" lasts longer.

## Fix

```
lookup.pending(kind)          name reaches nothing     view
───────────────────────────   ──────────────────────   ─────────────────────────────
false (loaded)                matchesNothing           "No results" (unchanged)
true  (tags/channels/inboxes) namesPending             feed not asked, shows loading,
                                                       lists once the names arrive
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-filters.test.ts`
- `apps/web/src/features/next-soup/queries/embedded-search.test.ts`
- `apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`

## Prior art

_not recorded_
