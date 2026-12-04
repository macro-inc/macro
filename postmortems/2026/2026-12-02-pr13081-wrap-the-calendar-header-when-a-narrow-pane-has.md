---
pr: 13081
title: "fix(desktop): wrap the calendar header when a narrow pane has no room"
date: 2026-12-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(desktop): wrap the calendar header when a narrow pane has no room

[#13081](https://github.com/macro-inc/macro/pull/13081), merged 2026-12-02.

## Symptom

The desktop calendar header clipped the Choose month control in a narrow pane.

## Root cause

In `calendar-view/components/Header.tsx`, the single row kept actions at fixed widths and squeezed the date title.

## Fix

Measure the available space and wrap actions below the date controls when the title cannot fit. Give an open search its own row in that layout.

## How it was found

Native Linux smoke and full checks reproduced the clipped control at a 440 px window.

## Prevention

No new regression test added.

## Prior art

None found.
