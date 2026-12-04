---
pr: 13744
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
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-card.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/components/booking-rule-sliders.tsx"
  - "apps/web/src/features/scheduling/components/booking-value-slider.tsx"
  - "apps/web/src/features/scheduling/components/event-editor.tsx"
  - "apps/web/src/features/scheduling/components/event-review.tsx"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "apps/web/src/features/scheduling/components/public-booking-profile.tsx"
  - "apps/web/src/features/scheduling/core/types.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/BookingLinks.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "apps/web/src/lib/core/util/duration.test.ts"
  - "apps/web/src/lib/core/util/duration.ts"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/booking-page.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(scheduling): write a booking link's duration one way everywhere

[#13744](https://github.com/macro-inc/macro/pull/13744), merged 2026-12-04.

## Symptom

A 75-minute booking link read "75m" in the Booking links list, "1.25 hours" in its details and the editor's review, "1 hour 15 mins" on the editor's Duration slider and "75 minutes" on the booking page, while form builder cards, the mention menu and the agent's booking link card said "75 min" or "75 minutes", and a booking made through it read "75 mins" in Bookings.

## Root cause

Each surface wrote the duration itself. The list appended `m` to the minutes, the review and details went through `describeBookingValue`, which writes any value in its largest unit with decimals, the slider had its own hours-and-mins branch, the booking page had a translated `{{count}} minutes` message, and the other surfaces appended `min`, `mins` or `minutes`. Nothing shared the format.

## Fix

`formatDuration(minutes, locale)` in `@core/util/duration.ts` writes hours and minutes in the locale's narrow units, joined as the locale joins units (`Intl.NumberFormat` and `Intl.ListFormat`; `Intl.DurationFormat` is past the browser floor): `30m`, `1h 15m`, `8h` in English, `30 Min.` in German. Every place a booking link's duration, or a booking's length, shows calls it. The booking page, which is translated, writes it in its language (`formatLocale()`). The owner screens, form builder, mention menu and agent card, which aren't translated yet, write it in English like the rest of their text. The Duration slider takes it through a `format` prop for its value and scale, replacing its hours-and-mins branch; what a screen reader reads for the slider spells the units out (`1 hour, 15 minutes`), since `1h 15m` can be read aloud as metres. The out-of-range error says "Duration must be between 5m and 8h.", like the scale above it. The booking page's `minutes` message is gone from every language.

## How it was found

A dev walk of the booking link editor read the same link's duration in the list, the details, the editor and the booking page.

## Prevention

`booking-link-editor.browser.e2e.ts` sets a link to 1 hour 15 minutes and expects `1h 15m` in the slider's tooltip (`1 hour, 15 minutes` for screen readers), its scale's `5m` and `8h`, the review, the list, the details and the booking page; Bookings to write a booking's length as `30m`; and a German browser's booking page to say `30 Min.`. `duration.test.ts` pins forms that read the same across the ICU versions Bun, Node and the browsers ship (German's narrow hour changed between them).

## Prior art

- #13652 wrote calendar event schedules in the interface language where the surface is translated and in English where it isn't; the same split decides each duration's locale here.
- #13620 and #13713 fixed the editor's duration boxes, not how a duration is written.
