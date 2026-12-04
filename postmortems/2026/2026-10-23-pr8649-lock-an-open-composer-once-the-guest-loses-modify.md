---
pr: 8649
title: "fix(calendar): lock an open composer once the guest loses modify rights"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/hooks/use-synced-calendar-event.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-synced-calendar-event.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): lock an open composer once the guest loses modify rights

[#8649](https://github.com/macro-inc/macro/pull/8649), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

If the organizer turned Modify event off while a guest had the event composer open, the guest's title, time, description, location and repeat stayed editable. Only Save found out: the server refused with `guests_cannot_modify` and #8627's refusal path then locked and reset the fields. The composer is opened with a snapshot of the event (a split param), so nothing that synced afterwards reached it. Found in the persona walkthrough on dev on October 23.

## Fix

```
organizer saves policy ──▶ Google ──▶ guest copy syncs ──▶ occurrence cache refreshes
                                                                     │
composer (open) ◀── useSyncedCalendarEvent(event's own day) ◀────────┘
   lock = refused || guestEditsRestricted(synced ?? opened)
   lock false → true: resetDetails() (reminders and guests kept) + toast
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx`
- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`
- `apps/web/src/features/calendar/hooks/use-synced-calendar-event.test.tsx`

## Prior art

_not recorded_
