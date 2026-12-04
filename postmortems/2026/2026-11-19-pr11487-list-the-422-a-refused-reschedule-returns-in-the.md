---
pr: 11487
title: "fix(calendar): list the 422 a refused reschedule returns in the API spec"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_scheduling"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-calendar/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "crates/calendar_scheduling/src/inbound/router.rs"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/src/entities/calendar/booking.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): list the 422 a refused reschedule returns in the API spec

[#11487](https://github.com/macro-inc/macro/pull/11487), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

When a host's calendar refuses a reschedule, `change_booking` answers 422 and the booking keeps its original time. Its OpenAPI responses didn't list that, so the generated web client and SDK error types left it out.

## Fix

- `crates/calendar_scheduling/src/inbound/router.rs`: `change_booking` lists `422` with a description. It is the only route in the calendar spec that can return it: approve and cancel record a refused calendar change on the booking instead of failing. The public token reschedule route can also answer 422, but it is not in the spec.
- Regenerated `apps/web/src/lib/service-clients/service-calendar` (`openapi.json`, `generated/client.ts`), `packages/sdk/specs/calendar.json` and `packages/sdk/generated/calendar/types.gen.ts`.
- `packages/sdk/src/entities/calendar/booking.ts`: `reschedule()` says it throws with status 422 when the calendar refuses the move.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
