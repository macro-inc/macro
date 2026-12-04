---
pr: 11310
title: "fix(routines): show one icon for a routine in its page and its top bar"
date: 2026-11-19
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity-appearance/AGENTS.md"
  - "apps/web/src/features/entity-appearance/entity-appearance.tsx"
  - "apps/web/src/features/routines/components/routine-editor.tsx"
  - "apps/web/src/features/routines/components/routine-icon.tsx"
  - "apps/web/src/features/routines/components/routine-run-button.tsx"
  - "apps/web/src/features/routines/routine-creator.test.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(routines): show one icon for a routine in its page and its top bar

[#11310](https://github.com/macro-inc/macro/pull/11310), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A routine's page drew two different icons for the same routine: the header
tile always showed a clock, and the top bar showed the routine type icon or
the chosen emoji. A chosen icon or colour showed in one place and not the
other.

## Fix

Both places now draw one `RoutineIcon`: the icon chosen for the routine,
tinted by its chosen colour, else the routine's first trigger's icon (the
same fallback the routines list uses).

```
appearance.icon ── set ──► chosen glyph ─┐
       │                                 ├─► tinted by appearance.color
       └─ unset ─► first trigger's icon ─┘
                  (clock with no trigger)
```

When the owner can change the icon, the top bar icon is the Change icon
button, as on documents and projects.

On touch the top bar floats over the page and ignores taps outside
islands, so on a phone none of the routine toolbar's controls could be
tapped (also true on main). The breadcrumbs now sit in the bar's title
island, and the tab pills and the split Run button take taps themselves;
the bar's empty space still passes taps through to the page.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/routine-creator.test.tsx`
- `apps/web/src/features/routines/routine-detail.test.tsx`

## Prior art

_not recorded_
