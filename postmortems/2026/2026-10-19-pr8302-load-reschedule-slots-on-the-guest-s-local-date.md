---
pr: 8302
title: "fix(scheduling): load reschedule slots on the guest's local date"
date: 2026-10-19
area: "scheduling"
crates:
  - "calendar_scheduling"
  - "web"
paths:
  - "apps/web/src/features/scheduling/components/reschedule-form.test.tsx"
  - "apps/web/src/features/scheduling/components/reschedule-form.tsx"
  - "apps/web/src/features/scheduling/queries/keys.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/queries/receipt.test.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "apps/web/src/lib/service-clients/service-email/scheduling.ts"
  - "crates/calendar_scheduling/AGENTS.md"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/management.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/domain/service/test/http_administration.rs"
  - "crates/calendar_scheduling/src/domain/service/test/replacement.rs"
  - "crates/calendar_scheduling/src/inbound/router.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(scheduling): load reschedule slots on the guest's local date

[#8302](https://github.com/macro-inc/macro/pull/8302), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Follow up to #8275. Rescheduling displays guest-local times but requests a host-local calendar day, so choosing October 20 in Tokyo can submit a meeting on October 21. Changing timezones during an availability request can also restore cleared choices when the old response arrives.

## Fix

- Pass the selected timezone through the form, availability cache key, and public API; gather slots from the saved host schedule across the guest's local day. Requests without `timeZone` retain their existing semantics.
- Include conflicts through the end of slots that cross guest midnight, retaining the booking's own reservation/event exclusions and host availability checks.
- Invalidate pending requests on timezone changes and guard submission while the date is empty or availability is loading.
- Add regressions for timezone forwarding and caching, cross-date availability, saved schedules, post-midnight conflicts, daylight-saving day bounds, legacy HTTP requests, and late responses. Update the scheduling guides.

[Desktop and mobile browser evidence](https://gab-dev.tail90e751.ts.net/reschedule-timezone-proof/) uses the real form controls with injected availability; no live bookings or invitations were created.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/components/reschedule-form.test.tsx`
- `apps/web/src/features/scheduling/queries/receipt.test.ts`

## Prior art

_not recorded_
