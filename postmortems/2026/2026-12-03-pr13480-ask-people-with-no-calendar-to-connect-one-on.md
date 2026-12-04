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
source: backfilled
---

# fix(calendar): ask people with no calendar to connect one on agent drafts

[#13480](https://github.com/macro-inc/macro/pull/13480), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

An agent's event draft whose requested calendar matches none of the viewer's inboxes said "The requested calendar is unavailable. Wait for it to sync or choose another calendar." even to someone with no calendar they can write to, for whom nothing will sync and there is nothing to choose. The draft now says "Connect a calendar to create this event." beside its Connect calendar button when no inbox of theirs holds the requested calendar, none has a writable calendar, and none is still discovering its first calendars; every other case, including a first sync and an inbox that needs access, keeps its wording.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx`

## Prior art

_not recorded_
