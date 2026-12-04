---
pr: 11312
title: "fix(calendar): explain the shared event calendar requirement"
date: 2026-11-18
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/AddToCalendarButton.tsx"
  - "apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "apps/web/tests/email-e2e/ledger/full-stack-only.tsv"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): explain the shared event calendar requirement

[#11312](https://github.com/macro-inc/macro/pull/11312), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A reader with only Outlook calendars sees a disabled Add to calendar
button on a shared event. Saving a shared event in Macro requires a
provider that can import it with its original iCalendar UID so the
invitation and saved copy resolve to the same event.

## Fix

- Show the writable Google Calendar requirement in place of the disabled
  action when the loaded list includes an Outlook calendar and no eligible
  Google calendar.
- Cover the explanation in the Outlook-only email scenario and the
  channel card's separate download action.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx`
- `apps/web/tests/email-e2e/full-stack-calendar.spec.ts`
- `apps/web/tests/email-e2e/ledger/full-stack-only.tsv`
- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`

## Prior art

_not recorded_
