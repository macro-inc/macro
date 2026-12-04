---
pr: 8562
title: "fix(calendar): open Email guests in its own composer when another is open"
date: 2026-10-22
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/focus-new-composer.test.ts"
  - "apps/web/src/features/calendar-view/components/focus-new-composer.ts"
  - "apps/web/src/features/calendar-view/components/use-forward-event-email.ts"
  - "apps/web/src/features/calendar-view/components/use-open-event-email.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): open Email guests in its own composer when another is open

[#8562](https://github.com/macro-inc/macro/pull/8562), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

With an email composer already open, `Email guests` focused that composer instead of opening a new one, which dropped the second event's recipients; it now passes `allowDuplicate` and opens its own composer, as Forward by email does since #8555. Every composer's To field shares one id, so both actions now focus the To field of the composer they open (`focus-new-composer.ts`) rather than the first one already on screen.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/focus-new-composer.test.ts`

## Prior art

_not recorded_
