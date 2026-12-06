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
source: enriched
---

# fix(scheduling): give a booking link only once a calendar is connected

[#12792](https://github.com/macro-inc/macro/pull/12792), merged 2026-12-01.

## Symptom

A user without a connected calendar could be given a personal booking link that could not accept bookings.

## Root cause

Reading the unsaved scheduling profile auto-created the default link without checking calendar availability, and the server admitted the write.

## Fix

`calendar_scheduling::Service::save` requires a bookable calendar to create a personal profile. The frontend creates the default only once a calendar is available and shows a connect action until then.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/scheduling/queries/source.test.ts`, `views/settings-view.test.tsx`, and `browser-test/booking.browser.e2e.ts` cover the default-link flow.

## Prior art

None found.
