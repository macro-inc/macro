---
pr: 7961
title: "fix(macrodb): enable hot_standby_feedback for the read replica"
date: 2026-10-14
area: "macrodb"
crates: []
paths:
  - "infra/stacks/macrodb/index.ts"
severity: internal
source: enriched
---

# fix(macrodb): enable hot_standby_feedback for the read replica

[#7961](https://github.com/macro-inc/macro/pull/7961), merged 2026-10-14.

## Symptom

The PostgreSQL read replica lagged by seconds and cancelled list queries with recovery conflicts. DM rows could still show an older message after the unread indicator appeared.

## Root cause

Primary vacuum removed row versions needed by active replica snapshots. With standby feedback disabled, WAL replay waited before cancelling conflicting replica reads.

## Fix

`infra/stacks/macrodb/index.ts` enables `hot_standby_feedback` in the database parameter groups. The standby reports its needed snapshot so primary vacuum preserves row versions it still reads.

## How it was found

Monitoring showed 2,449 snapshot conflicts in four hours, with no lock or buffer-pin conflicts. Application logs showed recovery-conflict cancellations.

## Prevention

No new regression test added.

## Prior art

- [#7962](https://github.com/macro-inc/macro/pull/7962): Addresses the other cause of stale DM rows identified in the PR.
