---
pr: 7769
title: "fix(cache): preserve navigation cause for uncertain enqueues"
date: 2026-10-08
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(cache): preserve navigation cause for uncertain enqueues

[#7769](https://github.com/macro-inc/macro/pull/7769), merged 2026-10-08.

## Symptom

Navigating away could report an expected GraphQL cache mutation cancellation as an error.

## Root cause

In `worker-host.ts`, the uncertain-enqueue wrapper kept the error code but discarded the original navigation error, so the Soup reporter could not recognize it.

## Fix

The wrapper now attaches the original error as its cause. `graphql-soup.ts` suppresses uncertain-enqueue reports caused by navigation while preserving the uncertainty classification.

## How it was found

_not recorded_

## Prevention

`worker-host.test.ts` and `graphql-soup.test.ts` check cause preservation and distinguish navigation from transport failures.

## Prior art

None found.
