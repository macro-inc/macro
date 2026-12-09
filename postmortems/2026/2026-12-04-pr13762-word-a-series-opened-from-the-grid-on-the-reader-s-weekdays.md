---
pr: 13762
title: "fix(calendar): word a series opened from the grid on the reader's weekdays"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts"
  - "apps/web/src/lib/queries/calendar/graphql/optimistic.ts"
  - "postmortems/2026/2026-12-04-pr13762-word-a-series-opened-from-the-grid-on-the-reader-s-weekdays.md"
severity: user-facing
source: written
---

# fix(calendar): word a series opened from the grid on the reader's weekdays

[#13762](https://github.com/macro-inc/macro/pull/13762), merged 2026-12-04.

## Symptom

Event details opened from the calendar grid could say a series repeats on
another weekday than the one beside it: a weekly time off held Thursdays at
9 pm in New York read "Fri, Dec 11 · Weekly on Thursday" for a reader in UTC
or London. The teammate time-off list, fixed by #13709, read it right.

## Root cause

#13709 words a rule on the reader's days from the event's zone
(`event.timeZone`). The server keeps an event's zone on the event alone:
occurrences read from `calendar_event_occurrences` carry no zone (since
#5202), so `mapCalendarOccurrence`, which took the zone from the
occurrence's time, gave every grid event none, and the rule was worded on
its own days. The teammate list reads occurrence times from the synced
provider payload, which keeps the zone, so it never had the gap.

## Fix

`mapCalendarOccurrence` gives an occurrence whose time names no zone the
series event's zone. That would have turned on event details' dormant
"Original time" line for every grid event, so the line now shows only when
the event's zone reads a different clock than the reader's
(`zoneReadsReaderClock`) and the zone isn't UTC, which Outlook gives every
meeting it imported from another calendar's invitation (most timed Outlook
events on dev). Dragging a one-off event on the grid now keeps its zone
instead of saving it in the reader's.

## How it was found

A dev verification walk of #13709 as a reader in another zone, opening the
same time off from the grid instead of the sidebar list.

## Prevention

The event details browser suite's `?series` fixture maps a series through
`mapCalendarOccurrence` from an occurrence without a zone, as the server
sends it, and reads it in UTC and New York; `?series=utc` reads one kept in
UTC as Outlook keeps it. `types.test.ts` pins the fallback and
`recurrence.test.ts` the clock comparison. The calendar `AGENTS.md` notes
where an occurrence's zone comes from.

## Prior art

- #13709: worded repeats on the reader's days, tested on the teammate list,
  whose times keep their zone; this extends it to grid events.
- #12098: made the local copy's occurrence zone-less so new events showed no
  extra Original time; the clock check keeps that for events in the reader's
  zone.
- #13468: listed a teammate's repeating time off once, on the same
  occurrence-key paths.
- #8671: named a weekly rule's weekday without BYDAY in event details, from
  the event's start, the same reading this needs a zone for.
- #6405: showed an occurrence's own content after a this_event edit, the
  other place an occurrence and its series disagree in `mapCalendarOccurrence`.
