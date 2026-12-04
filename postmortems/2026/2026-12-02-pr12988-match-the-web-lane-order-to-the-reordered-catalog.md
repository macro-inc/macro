---
pr: 12988
title: "fix(sync): match the web lane order to the reordered catalog"
date: 2026-12-02
area: "sync"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/sync/lane-order.ts"
  - "apps/web/src/lib/queries/soup/sync/lane-status.test.ts"
severity: user-facing
source: backfilled
---

# fix(sync): match the web lane order to the reordered catalog

[#12988](https://github.com/macro-inc/macro/pull/12988), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

#12584 reordered the server catalog's passes and its expected-lanes fixture: the first pass now streams the inbox, the near calendar and recent documents before tasks, and the second pass moves CRM contacts after the older email. #12589 added the web's mirror of that order (`SYNC_LANE_ORDER`, used by the sync debug view) with the old order, so `lane-order.test.ts` fails on `main`.

## Fix

- `SYNC_LANE_ORDER` in `apps/web/src/lib/queries/soup/sync/lane-order.ts` now matches `crates/soup_sync_stream/src/catalog/test/expected_lanes.json`.
- The lane-status test that pinned the debug view's old first-pass row order follows.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/sync/lane-status.test.ts`

## Prior art

_not recorded_
