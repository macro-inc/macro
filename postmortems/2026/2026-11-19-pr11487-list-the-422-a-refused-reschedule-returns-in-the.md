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
source: enriched
---

# fix(calendar): list the 422 a refused reschedule returns in the API spec

[#11487](https://github.com/macro-inc/macro/pull/11487), merged 2026-11-19.

## Symptom

Generated client errors omitted the 422 returned when the host calendar refused a booking reschedule.

## Root cause

The `change_booking` OpenAPI annotation did not declare the response.

## Fix

`calendar_scheduling/src/inbound/router.rs` documents 422 for `change_booking`. The generated web and SDK clients include it, and `booking.ts` describes the rejected reschedule.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
