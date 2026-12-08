---
pr: 13785
title: "fix(calendar): translate event mention times, reach their card by Tab"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/concepts/mentions.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/mention-time-label.test.ts"
  - "apps/web/src/features/calendar-view/mention-time-label.ts"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention-events.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention.tsx"
  - "apps/web/src/lib/core/component/hover-card-keyboard.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13785-translate-event-mention-times-reach-their-card-by-tab.md"
severity: user-facing
source: written
---

# fix(calendar): translate event mention times, reach their card by Tab

[#13785](https://github.com/macro-inc/macro/pull/13785).

## Symptom

A calendar event mention's chip said when the event starts in English
("Thursday at 3:00 PM") in every interface language, and named any future
event by a weekday: on a Friday, a meeting the Monday after next read
"Monday". On desktop, focusing the chip opened its card, but Tab went on to
the next mention, so the card's buttons (Ask to join, Add to calendar,
Download .ics, Join Macro call, Open) needed a mouse, and Escape closed the
card with the keyboard sent to the message list.

## Root cause

The chip's label came from the shared `formatDate` (`@core/util/date`), which
predates the interface languages and the calendar's 12/24-hour setting: it
joins a weekday and an English 12-hour time with a literal " at ", and names
a weekday whenever `differenceInCalendarDays(now, date) < 7`, which holds for
every future date because the difference is then negative. The helper was
written for timestamps of things already past (#7298), where that holds.

The card is a Kobalte hover card, portaled to the end of the page, so the
page's tab order passes it by; nothing moved focus into it. Kobalte's own
Escape closes it without deciding where focus goes, and before that the
channel's capture-phase hotkey takes Escape on the chip and returns the
keyboard to the list.

## Fix

The chip has its own label (`calendarMentionTimeLabel` in
`features/calendar-view/mention-time-label.ts`), formatted with
`formatLocale()` and joined by the card's own `calendar.previewDayTime`
message: the time alone for an event today, `calendar.today` for an all-day
one, the long weekday for one to six days ahead, and the short date (with
the year outside this one) for anything further or already past. Its time,
and the card's, follow the calendar's 12/24-hour setting. `formatDate` is
unchanged for its other callers.

`createHoverCardKeyboard` (`lib/core/component/hover-card-keyboard.ts`),
behind HoverCard's opt-in `keyboard` option, which only calendar mentions
outside an editor on desktop set, registers Tab and Escape on the chip's own
hotkey scope while the card is open: Tab moves to the card's first control,
and Escape closes the card ahead of the channel's hotkey, leaving the
keyboard on the chip. In the card, Shift+Tab from the first control returns
to the chip, Tab past the last goes on to what follows the chip, and Escape
focuses the chip before closing the card. Whatever else closes the card (a
scroll, the pointer leaving, another card opening), HoverCard moves the
keyboard to the chip first, while the card still reads open, so Kobalte's
open-on-focus doesn't open it again; a control that goes away or turns
disabled under the keyboard hands it to the control now in its place, also
while Safari and Firefox still report the disabled control as focused. The
chip reads the current day from `useCurrentDay`, so its label moves on past
midnight. Mouse and touch behavior are unchanged.

## How it was found

Dev checks of the translated calendar in German and Japanese, and a keyboard
walk of the mentioned event's card.

## Prevention

`mention-time-label.test.ts` pins the label in English, German and Japanese
at a fixed clock and zone: today, this week, a week away, next week, next
year, yesterday, all-day today, this week and next week, on both clocks.
`event-mention.browser.e2e.ts` reads the real chips in German and Japanese
at a fixed clock (with a next-week and a next-year meeting added to the
harness), with the 12-hour setting saved, and under an English browser;
it walks the card by keyboard over the app's hotkey engine, in a stand-in
message list whose Escape returns to the list as a channel's does: Tab into
each button and on to the next chip, Shift+Tab back, Enter on Ask to join,
Escape in the card and on the chip, the keyboard staying in the card when
Ask to join turns disabled and then into Requested, a scroll closing the
card around the keyboard, and the card mounting once per open; the keyboard
tests run in WebKit too, where a control that turns disabled stays focused
until the next frame, as in Firefox. Each fails on the code before this fix.

## Prior art

- #13770 translated the mentioned event's card, using `formatLocale()` at
  render time, but left the chip's label on `formatDate`.
- #13652 moved event schedules into the interface language, letting the
  messages choose the joiner between date and time.
- #7298 introduced `formatDate`'s within-a-week weekday, tested only for
  past dates.
- #11701, #11725 and #11727 made shared time controls follow the calendar's
  12/24-hour setting, which shared formatters had ignored.
- #13459: whoever consumes Escape decides where focus goes.
- #2757: an Escape that closes a mention menu must stop it reaching the
  hotkeys around it.
