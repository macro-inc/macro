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
source: enriched
---

# fix(sync): match the web lane order to the reordered catalog

[#12988](https://github.com/macro-inc/macro/pull/12988), merged 2026-12-02.

## Symptom

The web sync lane order test failed on main.

## Root cause

`SYNC_LANE_ORDER` still mirrored the previous server catalog order.

## Fix

`apps/web/src/lib/queries/soup/sync/lane-order.ts` aligns its passes with the catalog fixture. The debug view now lists the same sequence.

## How it was found

`lane-order.test.ts` exposed the server and web order mismatch.

## Prevention

`apps/web/src/lib/queries/soup/sync/lane-status.test.ts` updates the expected debug row order.

## Prior art

- [#12584](https://github.com/macro-inc/macro/pull/12584): Reordered the server catalog passes.
- [#12589](https://github.com/macro-inc/macro/pull/12589): Added the web mirror with the old lane order.
