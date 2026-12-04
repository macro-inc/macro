---
pr: 9603
title: "fix(connectors): one failed poll no longer ends a connect on a page"
date: 2026-11-24
area: "connectors"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/connectors/connect.test.ts"
  - "apps/web/src/lib/queries/connectors/connect.ts"
severity: user-facing
source: backfilled
---

# fix(connectors): one failed poll no longer ends a connect on a page

[#9603](https://github.com/macro-inc/macro/pull/9603), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

One network blip during a connect that runs on a page (Connect's consent, a vendor's OAuth) ended it with "Failed to connect" even though the account connected.

## Fix

`pollCompletion` in `apps/web/src/lib/queries/connectors/connect.ts` remembers a failed poll and keeps going; only the last answer counts, with three more tries after the tab closes. When it's connected or the deadline passes, the tab goes to the callback page, which closes itself.

## How it was found

_not recorded_

## Prevention

New tests in `connect.test.ts` fail on main and pass with this change: keeps polling through a failed poll, still records the connection when the poll after close fails, sends the tab to the self-closing page once connected, fails and retires the tab when polls fail until the deadline, retires a tab still open at the deadline. All 29 connector query tests pass. Not run in a browser since the rewrite (the original fix was, on a preview build). Typecheck and lint are left to CI, because local biome and oxlint runs stalled on this machine.

## Prior art

_not recorded_
