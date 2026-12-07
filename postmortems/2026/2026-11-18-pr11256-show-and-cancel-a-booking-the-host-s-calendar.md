---
pr: 11256
title: "fix(calendar): show and cancel a booking the host's calendar refused"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_scheduling"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-card.tsx"
  - "apps/web/src/features/scheduling/components/booking-details-dialog.tsx"
  - "apps/web/src/features/scheduling/components/booking-status.tsx"
  - "apps/web/src/features/scheduling/components/reschedule-form.test.tsx"
  - "apps/web/src/features/scheduling/components/reschedule-form.tsx"
  - "apps/web/src/features/scheduling/core/booking-error.ts"
  - "apps/web/src/features/scheduling/core/booking-list.test.ts"
  - "apps/web/src/features/scheduling/core/booking-list.ts"
  - "apps/web/src/features/scheduling/core/types.ts"
  - "apps/web/src/features/scheduling/public-booking.tsx"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/queries/receipt.test.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/booking.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/bookingAbandonedAt.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/models.rs"
  - "crates/calendar_scheduling/src/domain/recovery.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
  - "docs/design/calendar-scheduling-v1.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/src/entities/calendar/booking.ts"
severity: user-facing
source: enriched
---

# fix(calendar): show and cancel a booking the host's calendar refused

[#11256](https://github.com/macro-inc/macro/pull/11256), merged 2026-11-18.

## Symptom

A failed booking could still occupy its time while its receipt said the update was retrying and offered no Cancel action.

## Root cause

Abandonment was not represented consistently in receipts and cards. Cancellation of a refused original create could require the same writable calendar that had caused the refusal.

## Fix

The scheduling domain exposes abandonment and can release an unsent booking without deleting a provider event. Receipt and host surfaces show the failed state and allow cancellation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/scheduling/queries/receipt.test.ts`, `core/booking-list.test.ts`, and `components/reschedule-form.test.tsx` cover the changed receipt, booking actions, and refused reschedule.

## Prior art

- [#11207](https://github.com/macro-inc/macro/pull/11207): stopped retrying a booking refused by the host calendar.
