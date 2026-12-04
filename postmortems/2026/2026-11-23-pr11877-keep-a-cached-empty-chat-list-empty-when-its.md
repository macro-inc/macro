---
pr: 11877
title: "fix(desktop): keep a cached empty Chat list empty when its refresh fails offline"
date: 2026-11-23
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/features/channels-view/queries.ts"
severity: user-facing
source: enriched
---

# fix(desktop): keep a cached empty Chat list empty when its refresh fails offline

[#11877](https://github.com/macro-inc/macro/pull/11877), merged 2026-11-23.

## Symptom

Offline desktop Chat could display a conversation load error after its online cache had
already returned an empty list.

## Root cause

 `useChannelsDataSource` treated zero rows as an unanswered load and surfaced the
refresh error even when `hasPageData` was true.

## Fix

`apps/web/src/features/channels-view/queries.ts` checks whether a cached or fetched page
has answered. An answered empty page keeps the empty state after a network failure.

## How it was found

A native desktop run logged a cached page, zero rows, and a network refresh error while
showing the load error.

## Prevention

`apps/web/src/features/channels-view/queries.test.ts` covers an empty cached page whose
refresh fails.

## Prior art

None found.
