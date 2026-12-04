---
pr: 8682
title: "fix(soup): scope notification feed joins to the caller"
date: 2026-10-26
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/notified/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/notified/test/explain.rs"
severity: user-facing
source: backfilled
---

# fix(soup): scope notification feed joins to the caller

[#8682](https://github.com/macro-inc/macro/pull/8682), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

During the October 23 dev replica incident, one notified-feed query took 62.4 seconds to return 100 entities. Its plan scanned about 80,825 notifications and performed 80,825 lookups into user_notification before applying the caller filter. Other users' notifications should not drive this query's work.

## Fix

- Drive the notification join from the caller's live user_notification rows using a lateral primary-key lookup with an OFFSET 0 planner fence, following the existing work-feed query.
- Preserve latest-notification aggregation, cursor ordering, notification-state filters, and all entity access gates.
- Extend the local EXPLAIN diagnostic with 500,000 unrelated notifications, compare the old and new joins for identical ordered results, and document the join constraint in the Soup guide.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
