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
source: backfilled
---

# fix(calendar): explain first sync in email calendar actions

[#11352](https://github.com/macro-inc/macro/pull/11352), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

After linking a calendar, creating an event from mail could show an
empty calendar picker. Submitting that form could attempt to save
before there was a writable destination. The shared-event card already
said it was checking the connected calendar when invitation resolution
returned syncing. The gap was the unavailable add action while the
first calendar was still being discovered.

The hosted first-sync regression ran eight times per app revision,
using the same test and harness, one worker, and zero retries. On main
(`35f138e5fcc`), **0/8 passed**. All eight reached the shared-event card
and failed at the first “Syncing your calendar…” assertion. With the PR
app at `9559bd19d1c`, **2/8 passed end to end**. In the six other runs,
both syncing notices appeared and the edited event reached Gmail. Add
to calendar stayed disabled after discovery until the test timed out.
In all six failures the refresh reached the tab and the calendar delta
advanced its watermark. The follow-up network-only Calendars query
shared an operation key with a pending cache-first Calendars read.
Both received the old empty list from the browser cache. The refresh
produced no network request or write to the normalized calendar list,
so its caller rejected the missing network acknowledgment. The browser
cache diagnostic acknowledged the CalendarChanges write at revision 47
and its watermark commit at revision 48 before this warning.

The intermediate fix at `6e09f4ee699` passed 8/8 with a separate list
refresh on first-sync completion. The final fix at `274708ab223`
passed **8/8** without the first-sync-specific refresh. Every attempt
preserved the edit and wrote both events to Gmail in the same tab.

The overlapping-read unit regression failed 96/96 on `6e09f4ee699`
at the missing acknowledgment and passed 96/96 on `274708ab223`.
The two component regressions each passed 96/96 on the final head.

[Hosted main run](https://github.com/macro-inc/macro/actions/runs/44420254641)
[Hosted initial fix run](https://github.com/macro-inc/macro/actions/runs/44420367409)
[Hosted intermediate fix](https://github.com/macro-inc/macro/actions/runs/44425096695)
[Hosted list-refresh fix](https://github.com/macro-inc/macro/actions/runs/44429446666)
[Browser cache diagnostic](https://github.com/macro-inc/macro/actions/runs/44428121548)

## Fix

- Show first-sync status at the create and shared-event actions
  while a connected inbox is importing and has no discovered calendar.
  The notice matches the existing English calendar controls.
- Keep the event draft editable, pause submission during that state,
  and restore both controls in place when discovery completes.
- Give the normal delta list refresh its own network operation. It
  writes the same normalized `GraphqlUser.calendars` field, so mounted
  calendar lists can reread it through the existing cache notification.
- Exercise both actions in one tab by delaying discovery on the newly
  linked test mailbox. Assert that the edited title and the shared
  event both reach the provider.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/stubs/user-context.ts`
- `apps/web/src/features/calendar/components/composer/EventForm.calendar-refetch.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/src/features/email-thread/calendar-invitation.test.tsx`
- `apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts`
- `apps/web/src/lib/queries/calendar/tests/first-sync.test.tsx`
- `apps/web/src/lib/queries/calendar/tests/sync.test.ts`
- `apps/web/tests/email-e2e/README.md`
- `apps/web/tests/email-e2e/full-stack-calendar.spec.ts`
- `apps/web/tests/email-e2e/harness/fixtures.ts`
- `apps/web/tests/email-e2e/harness/local-stack.ts`
- `apps/web/tests/email-e2e/ledger/full-stack-only.tsv`
- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`

## Prior art

_not recorded_
