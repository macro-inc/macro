---
pr: 12792
title: "fix(scheduling): give a booking link only once a calendar is connected"
date: 2026-12-01
area: "scheduling"
crates:
  - "ai_tools"
  - "calendar_scheduling"
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "apps/web/src/features/scheduling/context/scheduling-context.tsx"
  - "apps/web/src/features/scheduling/primitives/create-scheduling-owner.ts"
  - "apps/web/src/features/scheduling/queries/booking-accounts.ts"
  - "apps/web/src/features/scheduling/queries/keys.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/features/scheduling/scheduling.tsx"
  - "apps/web/src/features/scheduling/views/booking-workspace-view.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "apps/web/src/features/scheduling/views/settings-view.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "crates/ai_tools/src/test/booking_links.rs"
  - "crates/calendar_scheduling/AGENTS.md"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/domain/service/test/booking_account.rs"
  - "crates/calendar_scheduling/src/inbound/router/test.rs"
  - "crates/calendar_scheduling/src/inbound/router/test/hang_up.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(scheduling): give a booking link only once a calendar is connected

[#12792](https://github.com/macro-inc/macro/pull/12792), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

An account that signs up and skips connecting an email or calendar still gets a personal booking link. The web app created the default link the first time Calendar's **Booking links** control read the person's scheduling profile. It never checked for a calendar, and the scheduling service accepted the save because the link names no inbox. With no calendar behind it, the link can't offer times (the availability check refuses a host with no calendar that can take a booking, so visitors see "Availability could not be loaded") and could never put a booked meeting on a calendar.

## Fix

```
before: Calendar opens ─► read profile ─► unsaved? ─► save default link   (no calendar check)

after:  Calendar / phone drawer / Scheduling workspace opens
          ├─ read profile (no side effects)
          └─ bookable calendar? ──no──► "Connect calendar" in place of links
                    │ yes
                    └─ profile unsaved? ─► save default link, once
        PUT /scheduling/settings ─► first personal save without a bookable calendar ─► 400
```

A bookable calendar is the set personal links already book on: a primary, writable calendar on one of the person's connected inboxes (`booking_accounts` on the server, `useBookingAccounts` on the web).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.test.tsx`
- `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts`
- `apps/web/src/features/scheduling/browser-test/fixture.tsx`
- `apps/web/src/features/scheduling/queries/source.test.ts`
- `apps/web/src/features/scheduling/views/settings-view.test.tsx`

## Prior art

_not recorded_
