---
pr: 8643
title: "fix(calendar): explain a hidden guest list instead of counting it"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/hooks/create-guest-invite-controller.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): explain a hidden guest list instead of counting it

[#8643](https://github.com/macro-inc/macro/pull/8643), merged 2026-10-23.

## Symptom

Guests seeing a hidden calendar guest list saw a count of one and copy saying only the organizer could invite, even when the organizer allowed invites.

## Root cause

A hidden guest copy contains only the viewer, and the invite path cannot safely write a full list from that partial copy. The UI treated the resulting restriction as organizer-only.

## Fix

Derive `guestListHidden` in `event-guest-editing.ts` and pass it to the event details and editor components. Show a hidden-list label and explain the invite restriction in terms of visibility.

## How it was found

The PR body records discovery during a guest persona walkthrough in dev.

## Prevention

No new regression test added.

## Prior art

None found.
