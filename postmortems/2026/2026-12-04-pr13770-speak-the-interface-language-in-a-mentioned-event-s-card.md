---
pr: 13770
title: "fix(calendar): speak the interface language in a mentioned event's card"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar-view/components/AddToCalendarButton.tsx"
  - "apps/web/src/features/calendar-view/components/SharedEventActions.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/team-ooo.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/lib/core/component/AccessErrorViews/Unauthorized.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention-events.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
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
  - "postmortems/2026/2026-12-04-pr13770-speak-the-interface-language-in-a-mentioned-event-s-card.md"
severity: user-facing
source: written
---

# fix(calendar): speak the interface language in a mentioned event's card

[#13770](https://github.com/macro-inc/macro/pull/13770), merged 2026-12-04.

## Symptom

In every interface language but English, the card a mentioned meeting opens
on hover in a channel or document showed English: where the viewer holds the
meeting, its dates and times, "Repeats", the attendee count, Ask to join and
its states, notes and toasts, Add to calendar, Download .ics, Open, the text
for a deleted meeting and the access card for one the viewer can't open.
Separately, a teammate's untitled time off read "Out of office" in English
on the sidebar's team time-off list and the card it opens, beside translated
dates.

## Root cause

The card predates the interface languages (#8288). It rendered English
string literals and formatted dates with formatters built at module load
without a locale, which follow the browser rather than the interface
language. As the calendar was translated surface by surface (#13516,
#13598, #13652, #13709, #13729, #13734, #13746, #13753), the hover card was
left out because it lives in the shared mention preview rather than the
calendar feature. Add to calendar and the access card are shared with
surfaces that aren't translated yet (the email invitation card, every other
item's preview), so neither could simply switch to `t()`. The untitled time
off fell back to an English literal in `use-team-ooo.ts` that #13598 missed.

## Fix

Every label, note, toast and accessible name on the card renders with `t()`
from `calendar.*` messages, translated into all 20 interface languages, and
its dates and times use `formatLocale()` at render time.
`AddToCalendarButton` takes an `english` option that the email invitation
card sets, and `Unauthorized` takes translated messages that only the
calendar event preview passes. An untitled teammate time off is named with
`calendar.teamOutOfOfficeUntitled`.

## How it was found

Dev checks of the translated calendar in German and Japanese.

## Prevention

`event-mention.browser.e2e.ts` hovers real mention chips for every state the
preview API answers (a shared series, an all-day meeting the viewer can't
join, a declined request, an invitation on the viewer's calendar, a deleted
meeting and one the viewer can't open) in German and Japanese, and fails on
any calendar or common message still in English (`language.ts`). It also
checks Ask to join's and Add to calendar's toasts, and the card's dates in
German under an English browser, the case a locale-less formatter gets
wrong; the suite answers every service the card calls itself. Each of these
fails on the code before this fix. `team-ooo.browser.e2e.ts` checks the
untitled time off's name, and `calendar-invitation.test.tsx` that the
invitation card keeps Add to calendar in English. The web and calendar
`AGENTS.md` list the hover card among the translated surfaces.

## Prior art

- #13734 translated event details and introduced the `english` option
  (`inEnglishWhen`) that Add to calendar takes here.
- #13753 translated the event composer and an agent's draft, leaving the
  email invitation card and the universal input's draft in English.
- #13598 translated team out of office but missed the untitled time off's
  fallback name.
- #13652 moved event schedules off locale-less date formatting; this card
  had its own formatters.
- #13709 worded repeats from translated messages.
- #13729 kept a shared message on its own key for the phone menu while the
  surface it shared it with stayed English.
- #13746 translated the setup banners, checking messages that load after the
  surface draws.
- #13695 kept the composer's title in one language.
- #13516 showed a message translated for one surface and reused by another.
- #8288 introduced interface languages and `inEnglish()`.
