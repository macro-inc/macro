---
pr: 9241
title: "fix(calendar): join a Macro call from the mention card instead of its raw link"
date: 2026-10-30
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-notes/meeting-reference.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): join a Macro call from the mention card instead of its raw link

[#9241](https://github.com/macro-inc/macro/pull/9241), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The calendar mention card printed a Macro call's long `/app/meet/join/<token>` link in both its location and its description. It now removes both with the helpers event details uses and shows one `Join Macro call` button to viewers who hold the meeting, which also closes the phone sheet or meeting-notes dialog around it, since native apps join in-app behind them. A read-only channel share gets neither the generated link nor the button, because channel shares never carry the join link, and Google Meet and Teams events are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/DocumentPreview.test.tsx`

## Prior art

_not recorded_
