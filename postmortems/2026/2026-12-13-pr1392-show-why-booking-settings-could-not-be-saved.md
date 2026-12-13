---
pr: 1392
title: "fix(scheduling): show why booking settings could not be saved"
date: 2026-12-13
area: "scheduling"
crates:
  - "calendar_scheduling_core"
  - "calendar_scheduling_inbound"
  - "web"
  - "docs"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/src/features/scheduling/components/availability-general-details.tsx"
  - "apps/web/src/features/scheduling/components/booking-page-editor.tsx"
  - "apps/web/src/features/scheduling/components/connect-calendar-prompt.tsx"
  - "apps/web/src/features/scheduling/components/event-editor.tsx"
  - "apps/web/src/features/scheduling/components/fields.tsx"
  - "apps/web/src/features/scheduling/context/scheduling-context.tsx"
  - "apps/web/src/features/scheduling/core/booking-error.ts"
  - "apps/web/src/features/scheduling/core/event-editor.ts"
  - "apps/web/src/features/scheduling/core/types.ts"
  - "apps/web/src/features/scheduling/primitives/booking-flow.test.ts"
  - "apps/web/src/features/scheduling/primitives/create-event-editor.ts"
  - "apps/web/src/features/scheduling/primitives/create-scheduling-owner.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/features/scheduling/scheduling.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "apps/web/src/features/scheduling/views/schedule-editor-view.tsx"
  - "apps/web/src/features/scheduling/views/schedule-fields-view.tsx"
  - "apps/web/src/lib/service-clients/service-email/client.test.ts"
  - "apps/web/src/lib/service-clients/service-email/scheduling.ts"
  - "crates/calendar/calendar_scheduling/core/src/availability.rs"
  - "crates/calendar/calendar_scheduling/core/src/models.rs"
  - "crates/calendar/calendar_scheduling/core/src/service.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test/booking_account.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test/booking_links.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test/page_name.rs"
  - "crates/calendar/calendar_scheduling/inbound/src/router.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(scheduling): show why booking settings could not be saved

[#1392](https://github.com/macro-inc/macro-internal/pull/1392).

## Symptom

A failed save could leave a booking page without a link or give the host only an HTTP status.

## Root cause

Older bundles attempted default link creation on reading an empty page, even without a calendar that could take bookings. They swallowed the refusal. The current client checked its calendar list but lost the server message if the list was stale. Explicit saves also discarded the response body. Separately, byte limits rejected multibyte text within the character limit.

## Fix

Report the failed rule with the message, record the rule on the save span, and show the reason where the host can correct it. Keep the calendar requirement and count text in characters.

## How it was found

Failed writes followed reads of small profiles. Replaying the earlier default link against an account without a writable calendar reproduced a refusal. Response sizes alone cannot identify every refusal.

## Prevention

Service tests exercise the same default link before and after connection and check multibyte limits. Web tests cover error decoding, stale account data and retrying a draft from the rejected field.

## Prior art

[The calendar requirement](2026-12-01-pr12792-give-a-booking-link-only-once-a-calendar-is.md) guards first creation while allowing existing pages to keep saving.
[Default page names](2026-12-04-pr13533-show-whose-booking-page-it-is-instead-of-my-calendar.md) must be resolved before checking the name limit.
