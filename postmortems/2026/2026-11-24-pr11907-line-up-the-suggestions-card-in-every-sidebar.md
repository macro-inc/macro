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
source: backfilled
---

# fix(routine-suggestions): line up the suggestions card in every sidebar

[#11907](https://github.com/macro-inc/macro/pull/11907), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The suggested routines card did not sit in the same place across the desktop
inner sidebars. Measured on a local stack (card edge to the New button above,
and to the next section below):

| Sidebar | Above | Below |
| --- | --- | --- |
| Email, Tasks, Drive, Customers, Calls, Reviews | 16px | 24px |
| Calendar | 8px | 24px |
| Chat (sections rail) | 8px | 11px |
| Chat (older rail, sections flag off) | 12px | 12px |

So the card jumped when switching between views.

## Fix

The common placement comes from rendering the card as the first child of a
default `ViewSidebar.Content`: its `--sidebar-content-inset` (1rem) top padding
puts the card 1rem under New, and its `--sidebar-section-gap` (1.5rem) gap
separates it from the next section. Calendar's Content starts with `pt-2`
instead, and both Chat rails mount the card outside Content, so each of those
three hosts now pads the card to land on the same 1rem / 1.5rem.

Padding rather than margin: `CollapseTransition` animates the card wrapper's
padding to zero when the card is hidden, so the hidden layout is the same as
before this change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
