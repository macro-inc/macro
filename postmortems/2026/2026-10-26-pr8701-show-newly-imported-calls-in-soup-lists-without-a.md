---
pr: 8701
title: "fix(soup): show newly imported calls in Soup lists without a reload"
date: 2026-10-26
area: "soup"
crates:
  - "soup_realtime"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/call-list-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/call-list-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/soup_realtime/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(soup): show newly imported calls in Soup lists without a reload

[#8701](https://github.com/macro-inc/macro/pull/8701), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

#8458 makes the backend publish a Soup patch when a Granola meeting is imported. When I validated it on dev (deployed 70c8952e), the imported call still needed a reload to appear:

- The web cache stores the `GraphqlSoupCall` from `soupUpdates`, but calls have no local predicate-index projection. `projection_partition` has no call entry, so the patch produces no projection mutations.
- Every list that can contain calls (the Calls tabs, Home All) compiles as Unsupported locally and keeps its cached network page.
- Nothing refetches those lists when a call patch arrives.

Task: MACRO-4060 (https://macro.com/app/task/01a16b4e-8905-7831-957b-42d79223a146)

## Fix

- `call-list-revalidation.ts`: when a `soupUpdates` result carries a `SoupUpdated` call, refresh the mounted Soup list readers whose filter can contain calls. Lists whose `callf` provably excludes calls are skipped; the rule (a positive nil `CallId`, possibly AND-ed) matches `item_filter_index`.
- `graphql-soup-websocket.ts`: route `soupUpdates` results through it.
- `soup_realtime` AGENTS.md: notes the client half.

Only imports emit call patches today, so the extra refetches are rare. Non-goals: a local call projection, and patching native call lifecycle events.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/graphql/call-list-revalidation.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`

## Prior art

_not recorded_
