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
source: enriched
---

# fix(search): read channel names from the server while the directory loads

[#12776](https://github.com/macro-inc/macro/pull/12776), merged 2026-12-01.

## Symptom

On a new device, a channel-only search could stay loading for more than a minute.

## Root cause

`search-operator-lookup.ts` resolved channel names only from Quick Access, which waited for the initial cache sync's channel lane to complete.

## Fix

`queries/channel/joined-names.ts` reads joined channel IDs and names from the server when the directory is still pending. The shared lookup resolves missing names once that request finishes.

## How it was found

Fresh-device development measurements showed channel names taking 86 to 107 seconds to appear.

## Prevention

`apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.tsx` covers server fallback and channel name resolution.

## Prior art

- [#12765](https://github.com/macro-inc/macro/pull/12765): Distinguished loading from empty results while operator names resolve.
- [#12245](https://github.com/macro-inc/macro/pull/12245): Fixed channel name matching for the same operator.
