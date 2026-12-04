---
pr: 11956
title: "fix(calendar): finish a booking whose visitor hangs up, without an error"
date: 2026-12-01
area: "calendar"
crates:
  - "calendar_scheduling"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/browser-test/playwright.config.ts"
  - "apps/web/src/features/scheduling/browser-test/vite.config.ts"
  - "apps/web/src/features/scheduling/components/booking-picker.test.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/primitives/booking-flow.test.ts"
  - "apps/web/src/features/scheduling/primitives/booking-flow.ts"
  - "apps/web/src/features/scheduling/queries/public.test.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "crates/calendar_scheduling/Cargo.toml"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/inbound/router.rs"
  - "crates/calendar_scheduling/src/inbound/router/test.rs"
  - "crates/calendar_scheduling/src/inbound/router/test/hang_up.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): finish a booking whose visitor hangs up, without an error

[#11956](https://github.com/macro-inc/macro/pull/11956), merged 2026-12-01.

## Symptom

A visitor whose booking request disconnected could see an uncertain result and wait minutes while the host saw Needs attention.

## Root cause

The calendar write ran inside the request future. Dropping that future after reservation left the booking in processing until the recovery worker took it.

## Fix

`calendar_scheduling/src/inbound/router.rs` runs booking changes on a separate task so a disconnected caller does not cancel the work. The booking service recognizes a replay of the same request. `booking-flow.ts` resends uncertain requests with the same ID and the receipt polls while processing.

## How it was found

A browser trace showed the HTTP request end while the calendar create was in flight, followed by recovery five minutes later.

## Prevention

`crates/calendar_scheduling/src/inbound/router/test/hang_up.rs` checks completion after HTTP disconnect. `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts` covers lost responses and the processing receipt.

## Prior art

None found.
