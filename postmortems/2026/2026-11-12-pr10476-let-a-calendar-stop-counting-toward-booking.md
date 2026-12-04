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
source: backfilled
---

# fix(calendar): let a calendar stop counting toward booking availability

[#10476](https://github.com/macro-inc/macro/pull/10476), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **One setting, one default.** `calendar_availability_preferences` still stores explicit choices only. Every SQL reader now defaults an unset calendar to "counts" (`COALESCE(preference.contributes_to_availability, true)`), which is what booking links have always done. The visible switch shows that one effective value, so it cannot disagree with any surface. A `VisibleCalendar` listing that omits the field now reads as counting.
- **Booking honors it.** `MacroCalendars::busy` (public slots, reschedule slots, and the agent and form booking tools) skips an occurrence unless a calendar holding it counts. One counting copy is enough. A copy on a calendar the host's listing does not know counts on its own, as does an event that names no calendar, so missing information never frees time. The host's calendars are read in process through the occurrence service, not through the calendar service's HTTP listing. A host on an older build could otherwise answer with the old default during a rolling deploy and free busy time.
- **Meetings the user is in still count**, on any calendar, through one shared rule (`labels::attends_meeting`) used by booking and team availability: the user is invited as a guest, or organizes the meeting with other guests on a copy they can change, and has not declined it. A solo entry that lists the inbox as organizer (Macro writes one on a primary calendar) is not a meeting. Neither is the mailbox organizer row Microsoft Graph puts on every event of a read-only calendar, nor a snapshot (a copy of a channel-shared event added to a calendar, whose guest row is that calendar). Before this change, team availability counted both, so turning such a calendar off did nothing.
- **Control.** Each row under Settings → Calendar → Connected calendars gets a **Busy** switch to the right of its color dot. Its accessible name is `<calendar> counts as busy`. It follows the settings precedent: a checkbox is browser-local visibility, a `ToggleSwitch` is a saved setting (as with Next meeting countdown). The visible label and the different control keep it apart from the visibility checkbox on the same row. The switch appears once the setting loads and saves optimistically. A failed save rolls back only that calendar and shows a toast. Loaded values stay on screen through a refetch error. The query waits for confirmed authentication. On touch devices the switch has a 44 px target. The footnote now explains Busy instead of saying hiding never affects booking. The team settings' "Calendars that count as busy" list is removed, so there is one control per calendar.
- **Phone.** Phones reach the same rows from the mobile Settings sheet's Calendar page. The calendar view's own phone settings sheet still lists accounts, not calendars. That sheet is a display menu like the desktop sidebar, which has no availability control either, so it is unchanged here.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-team/core/availability.test.ts`
- `apps/web/src/features/calendar/calendar-settings.test.tsx`
- `apps/web/src/features/calendar/components/connected-calendars.test.tsx`
- `apps/web/src/features/scheduling/browser-test/calendars.tsx`
- `apps/web/src/lib/queries/calendar/tests/availability.test.tsx`
- `apps/web/src/lib/queries/calendar/tests/team-cache.test.ts`
- `apps/web/src/lib/queries/calendar/tests/team.test.tsx`
- `apps/web/tests/calendar-team/README.md`
- `apps/web/tests/calendar-team/browser.ts`

## Prior art

_not recorded_
