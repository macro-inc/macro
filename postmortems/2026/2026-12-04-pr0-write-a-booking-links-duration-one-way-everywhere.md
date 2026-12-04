---
pr: 0
title: "fix(scheduling): write a booking link's duration one way everywhere"
date: 2026-12-04
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/components/builder/booking-card.tsx"
  - "apps/web/src/features/block-form/components/builder/booking-link-dialog.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/components/booking-value-slider.tsx"
  - "apps/web/src/features/scheduling/components/event-editor.tsx"
  - "apps/web/src/features/scheduling/components/event-review.tsx"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "apps/web/src/features/scheduling/components/public-booking-profile.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/BookingLinks.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "apps/web/src/lib/core/util/duration.test.ts"
  - "apps/web/src/lib/core/util/duration.ts"
  - "apps/web/src/lib/i18n/locales"
severity: user-facing
source: written
---

# fix(scheduling): write a booking link's duration one way everywhere

[#0](https://github.com/macro-inc/macro/pull/0), merged 2026-12-04.

## Symptom

A 75-minute booking link read "75m" in the Booking links list, "1.25 hours" in its details and the editor's review, "1 hour 15 mins" on the editor's Duration slider and "75 minutes" on the booking page, while form builder cards, the mention menu and the agent's booking link card said "75 min" or "75 minutes".

## Root cause

Each surface wrote the duration itself. The list appended `m` to the minutes, the review and details went through `describeBookingValue`, which writes any value in its largest unit with decimals, the slider had its own hours-and-mins branch, the booking page had a translated `{{count}} minutes` message, and the other surfaces appended `min` or `minutes`. Nothing shared the format.

## Fix

`formatDuration(minutes, locale)` in `@core/util/duration.ts` writes hours and minutes in the locale's narrow units, joined as the locale joins units (`Intl.NumberFormat` and `Intl.ListFormat`; `Intl.DurationFormat` is past the browser floor): `30m`, `1h 15m`, `8h` in English, `1 Std., 15 Min.` in German. Every place a booking link's duration shows calls it. The booking page, which is translated, writes it in its language (`formatLocale()`). The owner screens, form builder, mention menu and agent card, which aren't translated yet, write it in English like the rest of their text. The Duration slider takes it through a `format` prop for its value and scale, replacing its hours-and-mins branch. The booking page's `minutes` message is gone from every language.

## How it was found

A dev walk of the booking link editor read the same link's duration in the list, the details, the editor and the booking page.

## Prevention

`booking-link-editor.browser.e2e.ts` sets a link to 1 hour 15 minutes and expects `1h 15m` on the slider, its scale's `5m` and `8h`, the review, the list, the details and the booking page, and a German browser's booking page to say `30 Min.`. `duration.test.ts` pins the English, German and Japanese forms.

## Prior art

None found. #13620 and #13713 fixed the editor's duration boxes, not how a duration is written.
