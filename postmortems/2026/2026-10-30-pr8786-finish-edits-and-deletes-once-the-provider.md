---
pr: 8786
title: "fix(calendar): finish edits and deletes once the provider accepts them"
date: 2026-10-30
area: "calendar"
crates:
  - "email_api_client"
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): finish edits and deletes once the provider accepts them

[#8786](https://github.com/macro-inc/macro/pull/8786), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Save on an Outlook event looked inert for 20 to 30 s with Cancel disabled, and delete took about 14 s with no feedback, though both changes applied. In QA's dev session the Graph write was about 420 ms of a 478 ms `update_calendar_event` span in calendar-service. The form's next request went out about 29 s later. The update mutation's `onSettled` awaited the delta sync and viewport refetch, and those queued behind about 19 s of local soup evaluation in the calendar cache worker.

## Fix

TanStack Query keeps a mutation pending until the promise its `onSettled` returns has settled. Update, delete, and guest invite now start their invitation, preview, and viewport refreshes without returning them, so the mutation finishes when the provider answers. The optimistic patch already shows the change. A failed write still rolls back in `onError`, and a later write's `onMutate` still cancels an in-flight refetch.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/tests/mutations.test.tsx`

## Prior art

_not recorded_
