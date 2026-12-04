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
source: enriched
---

# fix(calendar): explain the shared event calendar requirement

[#11312](https://github.com/macro-inc/macro/pull/11312), merged 2026-11-18.

## Symptom

A user with only an Outlook calendar saw a disabled Add to calendar button on shared events with no explanation.

## Root cause

`AddToCalendarButton.tsx` filtered targets to eligible writable calendars but did not explain that Outlook could not preserve the original event UID.

## Fix

The component displays a writable Google Calendar requirement when the loaded list has Outlook and no eligible Google calendar. The channel card keeps its separate download action.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx` and `apps/web/tests/email-e2e/full-stack-calendar.spec.ts` cover the explanation and available actions.

## Prior art

None found.
