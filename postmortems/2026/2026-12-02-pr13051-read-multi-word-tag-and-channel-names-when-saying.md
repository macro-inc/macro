---
pr: 13051
title: "fix(search): read multi-word tag and channel names when saying why a search waits"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
severity: user-facing
source: enriched
---

# fix(search): read multi-word tag and channel names when saying why a search waits

[#13051](https://github.com/macro-inc/macro/pull/13051), merged 2026-12-02.

## Symptom

Search could show an unfinished-filter message for a query that actually had only excluded words after a multiword tag or channel name.

## Root cause

`searchWaitReason` reparsed the text without known names and read the rest of a multiword name as separate search text.

## Fix

Pass the operator lookup from desktop and mobile Search into `search-unmatched.ts`. Use the known names when determining why the query waits.

## How it was found

_not recorded_

## Prevention

`next-soup/core/search-unmatched.test.ts` and `command/queries/mobile-full-text-search.test.ts` cover multiword names with exclusion-only terms.

## Prior art

- [#13045](https://github.com/macro-inc/macro/pull/13045): Added the phone Search wait state for exclusion-only terms.
