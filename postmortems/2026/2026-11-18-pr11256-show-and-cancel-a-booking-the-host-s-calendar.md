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
source: backfilled
---

# fix(calendar): show and cancel a booking the host's calendar refused

[#11256](https://github.com/macro-inc/macro/pull/11256), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Once recovery gives up on a booking, the booking stays failed and keeps holding its time. That happens when the host's calendar refuses it, or when its meeting time passes while the calendar keeps failing (#11207). The booker's receipt still said the calendar update was being retried, and neither the receipt nor the host's booking dialog offered Cancel on a failed booking, so nobody could release the time.

Cancelling would not have freed it in the main case anyway. When a create is refused because the host has no writable calendar, the cancellation goes through `delete_created_event`, which needs that same writable calendar. So the cancellation was refused too.

## Fix

```
create refused on its first attempt ─► abandoned, unsent ─► Cancel ─► cancelled, time released
                                                                     (no calendar call)
any other abandoned booking ─────────► abandoned ─────────► Cancel ─► calendar accepts ─► cancelled
                                                                    └► calendar refuses ─► still abandoned,
                                                                                           both views say so
```

A refusal is decided before anything reaches the calendar, and a first attempt has nothing before it. So a create refused on its first attempt left no event behind; #11237's first-attempt revert uses the same reasoning. Every other abandoned booking still cancels through the calendar, so lost permission still never counts as a deletion.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/browser-test/fixture.tsx`
- `apps/web/src/features/scheduling/components/reschedule-form.test.tsx`
- `apps/web/src/features/scheduling/core/booking-list.test.ts`
- `apps/web/src/features/scheduling/queries/receipt.test.ts`
- `apps/web/src/features/scheduling/queries/source.test.ts`
- `apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx`

## Prior art

_not recorded_
