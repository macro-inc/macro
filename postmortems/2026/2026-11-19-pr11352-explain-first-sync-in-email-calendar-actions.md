---
pr: 11352
title: "fix(calendar): explain first sync in email calendar actions"
date: 2026-11-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/stubs/user-context.ts"
  - "apps/web/src/features/calendar/components/CalendarFirstSyncNotice.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.calendar-refetch.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/MobileEventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-parts.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-state.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/lib/queries/calendar/first-sync.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/keys.ts"
  - "apps/web/src/lib/queries/calendar/sync.ts"
  - "apps/web/src/lib/queries/calendar/tests/first-sync.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/sync.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/calendar.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/email-e2e/README.md"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "apps/web/tests/email-e2e/harness/fixtures.ts"
  - "apps/web/tests/email-e2e/harness/local-stack.ts"
  - "apps/web/tests/email-e2e/ledger/full-stack-only.tsv"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): explain first sync in email calendar actions

[#11352](https://github.com/macro-inc/macro/pull/11352), merged 2026-11-19.

## Symptom

Creating a calendar event from email during first sync could show an empty calendar picker and allow submission before a writable calendar existed.

## Root cause

The mail event creation path did not represent the first-sync state when no destination calendar had been discovered.

## Fix

Add `CalendarFirstSyncNotice.tsx` and surface first-sync availability in the email invitation action and calendar forms. Disable creation submission until a writable destination exists.

## How it was found

The PR body records hosted regression runs failing at the first sync notice assertion before the change.

## Prevention

No new regression test added.

## Prior art

None found.
