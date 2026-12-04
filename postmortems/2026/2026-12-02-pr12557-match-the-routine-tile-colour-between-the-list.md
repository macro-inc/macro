---
pr: 12557
title: "fix(routines): match the routine tile colour between the list and the routine page"
date: 2026-12-02
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/components/routine-card.tsx"
  - "apps/web/src/features/routines/components/routine-editor.tsx"
  - "apps/web/src/features/routines/components/routine-icon.test.tsx"
  - "apps/web/src/features/routines/components/routine-icon.tsx"
  - "apps/web/src/features/routines/components/routine-row.tsx"
  - "apps/web/src/features/routines/routine-creator.test.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "apps/web/src/features/routines/views/routine-new.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(routines): match the routine tile colour between the list and the routine page

[#12557](https://github.com/macro-inc/macro/pull/12557), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A routine's icon tile had different colours in the routines list and on the routine's own page. The list card tints its tile by the chosen colour, else by the trigger's area (channel purple, schedule orange, task green, …), and greys it while the routine is off. The page header always drew the tile in the accent colour (`bg-accent-bg text-accent`), so a channel routine showed purple in the list and blue once opened, and a chosen colour tinted only the glyph, not the tile behind it. A routine that was off and had a chosen colour also showed a coloured glyph on the list's grey tile.

## Fix

- `RoutineTile` (`routines/components/routine-icon.tsx`) is now the one tile both surfaces draw: chosen colour, else `triggerTint(trigger)`, grey while off. The trigger-to-tint mapping moved there from `routine-card.tsx`.
- `RoutineIcon` takes `inheritColor`, so inside a tile the glyph follows the tile's colour (an off routine's chosen colour no longer leaks onto the grey tile).
- `RoutineCard` and the `RoutineEditor` header both render `RoutineTile`; the editor takes `off`, which the routine detail view sets from whether the routine is on, so the page greys the tile like the list does. The new-routine page sets it from its Enabled switch. The breadcrumb and mobile header keep the bare glyph, in the chosen colour or the bar's ink, as other items' breadcrumbs do.
- The routines table (`routine-row.tsx`, the touch list) now draws `RoutineIcon` with the routine's appearance instead of the bare trigger icon, so a chosen icon and colour match the page there too; without them, or while the routine is off, it keeps the muted ink.
- `routine-icon.test.tsx` renders the list card and the page header for channel, task and schedule defaults, a chosen colour, and an off routine, and checks both draw the same tile. The detail and creator tests now read a page icon's colour from its tile.
- `docs/agent-guide/navigation.md` notes the page header shares the card's tile.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/components/routine-icon.test.tsx`
- `apps/web/src/features/routines/routine-creator.test.tsx`
- `apps/web/src/features/routines/routine-detail.test.tsx`

## Prior art

_not recorded_
