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
source: enriched
---

# fix(scheduling): load reschedule slots on the guest's local date

[#8302](https://github.com/macro-inc/macro/pull/8302), merged 2026-10-19.

## Symptom

The reschedule form could show a guest-local time for one day but submit a meeting on the next. An old availability response could also restore choices after a timezone change.

## Root cause

The form requested a host-local date and omitted the guest timezone from its request and cache key.

## Fix

The reschedule form, public query, and scheduling API carry the selected timezone. The service collects slots over the guest's day, and the form invalidates stale responses and guards submission while availability loads.

## How it was found

_not recorded_

## Prevention

`scheduling/queries/receipt.test.ts` covers timezone forwarding and cache keys. `calendar_scheduling/src/domain/service/test/replacement.rs` and `http_administration.rs` cover local-day slot and API behavior.

## Prior art

- [#8275](https://github.com/macro-inc/macro/pull/8275): Displayed reschedule times in the user's timezone.
