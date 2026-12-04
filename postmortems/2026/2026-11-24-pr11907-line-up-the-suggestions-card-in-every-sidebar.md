---
pr: 11907
title: "fix(routine-suggestions): line up the suggestions card in every sidebar"
date: 2026-11-24
area: "routine-suggestions"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: enriched
---

# fix(routine-suggestions): line up the suggestions card in every sidebar

[#11907](https://github.com/macro-inc/macro/pull/11907), merged 2026-11-24.

## Symptom

The suggested routines card shifted vertically when switching desktop sidebars.

## Root cause

Calendar used smaller top padding, and the two Chat rails mounted their cards outside the standard `ViewSidebar.Content` spacing.

## Fix

`CalendarSidebar.tsx` and both `ExpandedChannelsRail.tsx` implementations adjust card spacing to match the shared inset and section gap. The guide records the placement.

## How it was found

Local layout measurements showed different gaps above and below the card in Calendar and Chat.

## Prevention

No new regression test added.

## Prior art

None found.
