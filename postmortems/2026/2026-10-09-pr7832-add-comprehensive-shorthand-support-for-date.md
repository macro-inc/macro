---
pr: 7832
title: "fix(reminders): add comprehensive shorthand support for date parsing"
date: 2026-10-09
area: "reminders"
crates:
  - "web"
paths:
  - "apps/web/src/features/reminders/components/email-reminder-form.test.tsx"
  - "apps/web/src/features/reminders/primitives/create-reminder-time-options.test.ts"
  - "apps/web/src/lib/core/util/dateParser.ts"
  - "apps/web/src/lib/core/util/dateSearch/parseTime.ts"
  - "apps/web/src/lib/core/util/dateSearch/presets.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.test.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.ts"
severity: user-facing
source: enriched
---

# fix(reminders): add comprehensive shorthand support for date parsing

[#7832](https://github.com/macro-inc/macro/pull/7832), merged 2026-10-09.

## Symptom

In Remind me, shorthand such as “tmrw 8p” could leave the future-time hint instead of producing a reminder option.

## Root cause

`parseTime.ts` required full meridiems and did not treat bare hours after date words as times. Tomorrow and weekday aliases were incomplete across the date parser and search presets.

## Fix

Accept short and compact time forms and recognize bare hours in date contexts. Add tomorrow and weekday aliases in the parser and presets, and score those keywords in `useDateSearch.ts`.

## How it was found

Screenshots showed shorthand input leaving the modal in its empty state.

## Prevention

`useDateSearch.test.ts`, `create-reminder-time-options.test.ts`, and `email-reminder-form.test.tsx` cover shorthand in parsing, options, and the email form.

## Prior art

None found.
