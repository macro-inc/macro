---
pr: 10476
title: "fix(calendar): let a calendar stop counting toward booking availability"
date: 2026-11-12
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_scheduling"
  - "docs"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-2d14e57813564cf89c208d9f8f7079f9adb1021c99676a51df351c79399e3825.json"
  - ".sqlx/query-425fc053b175cef3337a4530449b314c83ddbdf3765eb65dcfbff9546e84630e.json"
  - ".sqlx/query-4f571edfd978a474d4878b0a637959eab7dbc832f35ddf312e1d545ddb9accfa.json"
  - ".sqlx/query-8b4f3050bf0169c028d0a6d99b1f455cce8c3f18e8a2f7dcfb423859537ecc2b.json"
  - ".sqlx/query-b6d4625b6d4c058116feded96e97884cc7a7717ed4a5700966a3d23c674cce21.json"
  - ".sqlx/query-fedcb133dd9ba625014a0aee5129c3e3cfd470cc4f0c008cb1a670e6333535b7.json"
  - "apps/docs/product/booking-links.mdx"
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-team/calendar-team.tsx"
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/features/calendar-team/core/availability.test.ts"
  - "apps/web/src/features/calendar-team/core/availability.ts"
  - "apps/web/src/features/calendar/calendar-settings.test.tsx"
  - "apps/web/src/features/calendar/calendar-settings.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.test.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/scheduling/browser-test/calendars.tsx"
  - "apps/web/src/lib/queries/calendar/availability.ts"
  - "apps/web/src/lib/queries/calendar/keys.ts"
  - "apps/web/src/lib/queries/calendar/setting-saves.ts"
  - "apps/web/src/lib/queries/calendar/team-cache.ts"
  - "apps/web/src/lib/queries/calendar/team-keys.ts"
  - "apps/web/src/lib/queries/calendar/team.ts"
  - "apps/web/src/lib/queries/calendar/tests/availability.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/team-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/tests/team.test.tsx"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/visibleCalendar.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/tests/calendar-team/README.md"
  - "apps/web/tests/calendar-team/browser.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/labels.rs"
  - "crates/calendar_events/src/domain/labels/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/team/models.rs"
  - "crates/calendar_events/src/domain/team_availability/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/changes.rs"
  - "crates/calendar_events/src/outbound/pg/test/event_labels.rs"
  - "crates/calendar_events/src/outbound/pg/test/team_sharing.rs"
  - "crates/calendar_events/src/outbound/pg_team.rs"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services/test.rs"
  - "docs/agent-guide/calendar.md"
  - "docs/design/calendar-team-sharing.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/src/entities/calendar/calendar.ts"
severity: user-facing
source: enriched
---

# fix(calendar): let a calendar stop counting toward booking availability

[#10476](https://github.com/macro-inc/macro/pull/10476), merged 2026-11-12.

## Symptom

Booking pages could count events on calendars the host wanted to exclude from availability.

## Root cause

Booking queries ignored per-calendar availability preferences, and the setting was available only through team settings behind a flag.

## Fix

`calendar_scheduling/src/outbound/macro_services.rs` applies availability preferences to booking. Calendar SQL readers share the default that an unset calendar counts, and `connected-calendars.tsx` exposes a Busy switch for each calendar.

## How it was found

_not recorded_

## Prevention

`crates/calendar_scheduling/src/outbound/macro_services/test.rs` covers booking availability. Calendar event model and team availability tests plus `connected-calendars.test.tsx` cover the shared preference.

## Prior art

None found.
