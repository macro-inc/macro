---
pr: 1311
title: "fix(calendar): find time zones by abbreviation, common name and accentless city"
date: 2026-12-12
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/components/timezone-select/TimezoneSelect.tsx"
  - "apps/web/src/components/timezone-select/timezone-search.test.ts"
  - "apps/web/src/components/timezone-select/timezone-search.ts"
  - "apps/web/src/features/calendar-time-zone/components/time-zone-picker-sheet.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerTimeZone.tsx"
  - "apps/web/tests/functional/calendar-composer-times.spec.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): find time zones by abbreviation, common name and accentless city

[#1311](https://github.com/macro-inc/macro-internal/pull/1311).

## Symptom

The desktop time zone picker (event editor, calendar settings, booking pages)
found nothing for PST, Eastern or São Paulo. 'est' highlighted the first zone
whose id contained the letters, such as America/Creston, and 'tok' listed
Antarctica/Vostok before Asia/Tokyo. Since Enter picks the highlighted match,
that order decided the pick. The phone lists found PST but listed matches
alphabetically, and missed Eastern and accents too.

## Root cause

The desktop picker matched only the zone id, and the phone lists matched the
id plus today's short name, each with its own substring test, in list order.
No surface knew a zone's common name, its abbreviations in other English
locales (India's IST, Britain's CET), or which zone people mean by a shared
name.

## Fix

One matcher, `searchTimeZones`, serves the desktop picker and both phone lists.
It folds accents and reads each zone's letter abbreviations in winter and
summer, its generic and long names, the offset its row shows, and the English
abbreviations of CLDR's main (golden) zones, shared with every zone of the same
long name on that date. Matches rank: exact abbreviation or shown offset, city
or a word of a common name starting with the search, any word (or each of its
words) starting one, then anywhere. Within a tier, the current zone, the
device's zone and the main zone lead, then list order. Main zones are listed
under both names engines use (Asia/Calcutta and Asia/Kolkata). The desktop
picker hands Kobalte the ranked matches first, so its highlight lands on the
best one. The names are built in short tasks once a picker's trigger is focused
or a phone list opens.

## How it was found

A keyboard walk of the event editor's time zone field during calendar polish.

## Prevention

`timezone-search.test.ts` pins the first pick for est, PST, pt, cst, ist, cet,
aest, bst, tok, eastern, eastern time, japan time, central, india, offsets, São
Paulo, Bogotá and gmt, zones without daylight saving (Brisbane, Phoenix), a
zone listed by its newer name, the current and device zones leading, and a
German locale; it pins the device zone, so it doesn't depend on the machine's.
`calendar-composer-times.spec.ts` types those searches into the event editor's
real picker and checks the highlighted and first rows. Without the fix, 'est'
highlights America/Creston.

## Prior art

- [#879](https://github.com/macro-inc/macro-internal/pull/879): Enter picks
  the first filtered option, so the ranking decides the pick; the highlight is
  set after Kobalte clears it.
- [#891](https://github.com/macro-inc/macro-internal/pull/891): the same
  picker's keyboard open; Kobalte's own `open` keeps the current zone
  highlighted.
- [#9111](https://github.com/macro-inc/macro/pull/9111) and
  [#11046](https://github.com/macro-inc/macro/pull/11046): equal-score
  matches fell to another order; ranked tiers with the old order only as the
  tie-break, as here.
