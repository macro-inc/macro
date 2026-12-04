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
source: backfilled
---

# fix(reminders): add comprehensive shorthand support for date parsing

[#7832](https://github.com/macro-inc/macro/pull/7832), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the Remind me modal so shorthand inputs like `TMRW`, `tmrw 8`, and `tmrw 8p` resolve to a real future time instead of the empty-state hint.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/reminders/components/email-reminder-form.test.tsx`
- `apps/web/src/features/reminders/primitives/create-reminder-time-options.test.ts`
- `apps/web/src/lib/core/util/dateSearch/useDateSearch.test.ts`

## Prior art

_not recorded_
