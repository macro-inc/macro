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
source: enriched
---

# fix(calendar): open Email guests in its own composer when another is open

[#8562](https://github.com/macro-inc/macro/pull/8562), merged 2026-10-22.

## Symptom

With an email composer open, Email Guests could focus it and lose the new event's recipients. The focus helper could also select the wrong To input.

## Root cause

`use-open-event-email.ts` omitted the option to open a duplicate composer, and both calendar email actions looked up a To ID shared across composers.

## Fix

Email Guests opens a separate composer. `focus-new-composer.ts` records the existing inputs and waits for the new To field, which both email actions now use.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/focus-new-composer.test.ts` covers selecting the newly mounted composer input.

## Prior art

- [#8555](https://github.com/macro-inc/macro/pull/8555): Previously enabled a separate composer for Forward by Email.
