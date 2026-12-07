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
source: enriched
---

# fix(calendar): lock an open composer once the guest loses modify rights

[#8649](https://github.com/macro-inc/macro/pull/8649), merged 2026-10-23.

## Symptom

When an organizer revoked guest editing, a guest's open event composer could remain editable until Save failed.

## Root cause

`EventComposerSplit` used only the event snapshot passed at open. It did not receive updated guest permissions from sync.

## Fix

The composer supplies `useSyncedCalendarEvent` to `use-event-editor.ts`. When synced permissions lock event details, it resets those fields while keeping guest and reminder edits.

## How it was found

A dev walkthrough reproduced saving after the organizer revoked editing.

## Prevention

`apps/web/src/features/calendar/hooks/use-synced-calendar-event.test.tsx` and `use-event-editor.test.ts` cover synced lookup and permission-driven locking.

## Prior art

- [#8627](https://github.com/macro-inc/macro/pull/8627): locked guest detail edits after a server refusal.
