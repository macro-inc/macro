---
pr: 8081
title: "fix(calendar): show busy-only teammates' out-of-office without titles"
date: 2026-10-15
area: "calendar"
crates:
  - "calendar_events"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-9e1ae17b9304f7cfd5e102fafde29a567e00c33e110104de975d847ba207e483.json"
  - ".sqlx/query-daf4ceb8675891ee6383e3e5c6edb5a6fe628ce324423e8aefd430af3c490b7a.json"
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/teamOutOfOfficeItem.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/teamOutOfOfficeItemTitle.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/inbound/axum_router.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg_team/ooo.rs"
  - "docs/calendar-team-sharing.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(calendar): show busy-only teammates' out-of-office without titles

[#8081](https://github.com/macro-inc/macro/pull/8081), merged 2026-10-15.

## Symptom

The team calendar's out-of-office overlay was empty in production.

## Root cause

In `calendar_events/src/outbound/pg_team/ooo.rs`, the query required an explicit all-details sharing row. Users with no row defaulted to busy-only and were excluded.

## Fix

Left-join sharing settings and include busy-only out-of-office blocks with a generic label. Return titles only for all-details sharing and represent title-free blocks as busy in `use-team-ooo.ts`.

## How it was found

_not recorded_

## Prevention

Update repository coverage in `crates/calendar_events/src/outbound/pg/test.rs`.

## Prior art

- [#7741](https://github.com/macro-inc/macro/pull/7741): Introduced the explicit all-details requirement that emptied the overlay under default settings.
