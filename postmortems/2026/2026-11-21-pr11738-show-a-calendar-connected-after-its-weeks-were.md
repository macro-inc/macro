---
pr: 11738
title: "fix(calendar): show a calendar connected after its weeks were cached"
date: 2026-11-21
area: "calendar"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "crates/client/cache-core/src/calendar/test.rs"
  - "crates/client/cache-core/src/calendar/watermark.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): show a calendar connected after its weeks were cached

[#11738](https://github.com/macro-inc/macro/pull/11738), merged 2026-11-21.

## Symptom

After connecting a calendar, weeks cached before the connection could stay empty until a reload.

## Root cause

Delta sync skipped an empty watermark, and merging a new page could advance a newly visible inbox's watermark without filling earlier cached weeks.

## Fix

Ask for the server watermark when the stored one is empty and reset when the first inbox appears. Keep new links untracked in existing watermark merges so delta can reset, then restart the calendar backfill.

## How it was found

A full-stack test showed a connected calendar's stored event missing from an already open day.

## Prevention

Cover watermark and reset cases in `cache-core/src/calendar/test.rs` and `sync-controller.test.ts`. Add the connection scenario in `apps/web/tests/email-e2e/full-stack-calendar.spec.ts`.

## Prior art

None found.
