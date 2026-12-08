---
pr: 13480
title: "fix(calendar): ask people with no calendar to connect one on agent drafts"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): ask people with no calendar to connect one on agent drafts

[#13480](https://github.com/macro-inc/macro/pull/13480), merged 2026-12-03.

## Symptom

An agent calendar event draft told viewers to wait or choose another calendar even when they had no calendar available to choose.

## Root cause

`CalendarDraftComposerContent` reused its requested-calendar-unavailable copy for viewers with no matching inbox, no writable calendars, and no first sync in progress.

## Fix

Add `noCalendarToChoose` in `DraftComposer.tsx` and show Connect a calendar to create this event when all three conditions hold. Keep the first-sync and reconnect messages for those states.

## How it was found

_not recorded_

## Prevention

`DraftComposer.test.tsx` checks connection guidance and preserves the wait and reconnect cases.

## Prior art

None found.
