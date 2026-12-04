---
pr: 410
title: "fix(soup): syncservice wakeup on enity with evth mount"
date: 2025-12-02
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/core/signal/preview.ts"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/service-sync/client.ts"
severity: user-facing
source: enriched
---

# fix(soup): syncservice wakeup on enity with evth mount

[#410](https://github.com/macro-inc/macro/pull/410), merged 2025-12-02.

## Symptom

Fetching document list pages sent sync wakeup requests for each Markdown item in the results.

## Root cause

The paginated GET and POST fetchers in `dss.ts` called `wakeup` for every fetched Markdown document. That tied wakeups to page fetches irrespective of whether the corresponding rows mounted.

## Fix

`EntityWithEverything.tsx` and `KonsoleItem.tsx` schedule Markdown wakeups on mount and cancel them during cleanup. The preview fetcher and the mounted components use `safeWakeup` in `service-sync/client.ts`, which delays requests and deduplicates pending and recent wakeups per document.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
