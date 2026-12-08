---
pr: 14434
title: "fix(settings): find every Calendar setting in Settings search"
date: 2026-12-06
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/features/calendar-time-zone/views/mobile/time-zone-settings.tsx"
  - "apps/web/src/features/calendar-time-zone/views/time-zone-settings.tsx"
  - "apps/web/src/features/calendar/browser-test/settings-language.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/settings/MobileSettings.tsx"
  - "apps/web/src/features/settings/MobileSettingsSheet.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "apps/web/src/features/settings/core/settings-search.test.ts"
  - "apps/web/src/features/settings/core/settings-search.ts"
  - "docs/agent-guide/settings.md"
  - "postmortems/2026/2026-12-06-pr14434-find-every-calendar-setting-in-settings-search.md"
severity: user-facing
source: written
---

# fix(settings): find every Calendar setting in Settings search

[#14434](https://github.com/macro-inc/macro/pull/14434), opened 2026-12-06.

## Symptom

Settings search found only two rows of Settings → Calendar, Connected
calendars and Next meeting countdown. Searching `time zone`, `share`,
`sharing` or `busy` listed no Calendar setting, though the page has Your time
zone, Ask when this device is in another time zone, Team sharing, each
calendar's Busy switch and Calendar accounts.

## Root cause

The search index (`SETTINGS` in `settings-search.ts`) is a hand-kept list,
and nobody added the Calendar rows that came after its first two. Even an
entry would not have reached them: a result scrolls to the row whose
`data-settings-target` matches its target, and these rows took their target
from their label, which #13802 translated, so in German or Japanese the slug
was no longer the English one an entry names.

## Fix

The index lists every row of Settings → Calendar with English words: Calendar
accounts, Connected calendars, Busy calendars, Your time zone, Ask when this
device is in another time zone, Next meeting countdown and Team sharing. Each
row it targets now passes an English `target` (Calendar accounts, both time
zone rows on desktop and touch, and the Team sharing section). The time zone
rows and Team sharing are listed only while `enable-calendar-time-zone-setting`
and `enable-calendar-team-sharing` are on, as the page shows them, through two
new `searchSettings` options that Settings and the phone Settings sheet pass.

## How it was found

A walk of Settings → Calendar on dev, searching for each row.

## Prevention

`settings-search.test.ts` searches `time zone`, `share`, `sharing`,
`share with teammates`, `busy`, `turn off calendar` and `countdown` and checks
each finds its Calendar row and target, and that the time zone and sharing
entries follow their flags. The calendar suite's
`settings-language.browser.e2e.ts` renders the real Settings → Calendar in
German and Japanese and checks every target the index names is on its row;
without the new `target` props it fails.

## Prior art

- #13802: translated Settings → Calendar and added `target` to `SettingsRow`
  so a translated row keeps an English target; it gave one to the two rows the
  index already had, not the rest.
- #12579: gated the WhatsApp on mobile entry on its flag
  (`whatsappLinked`), the precedent for the two new options.
