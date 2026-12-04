---
pr: 10657
title: "fix(routine-suggestions): size every suggestion card like the dialog's"
date: 2026-11-13
area: "routine-suggestions"
crates:
  - "web"
paths:
  - "apps/web/src/features/routine-suggestions/components/routine-suggestions-card.tsx"
  - "apps/web/src/features/routine-suggestions/components/suggestion-card.tsx"
  - "apps/web/src/features/routine-suggestions/views/suggestion-list-view.test.tsx"
  - "apps/web/src/features/routine-suggestions/views/suggestion-list-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/routine-suggestions.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: backfilled
---

# fix(routine-suggestions): size every suggestion card like the dialog's

[#10657](https://github.com/macro-inc/macro/pull/10657), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The routine suggestion cards were hard to read. The **Suggested for you** row above the routines list and the Discover tab fit four or five cards of 15rem into a row (241×118 px at a 1600 px window), so titles, the trigger → step chain and the knob sentence were cut short. The sidebar dialog's cards lay out the same content with room to read it, at a size that suits every place a suggestion shows. The **N routines for you** card at the top of view sidebars drew its border as a violet-to-blue gradient, which no other card in the app uses.

## Fix

- `suggestion-card.tsx`: one `SuggestionCard` replaces the dialog and Discover cards. It uses the dialog card's layout (icon and badges, title, knob sentence, chain, then AI's reason beside the action below a divider), on `RoutineSurface` on pages and on a depth-3 `Card` in the dialog, like `StarterTemplateCard`.
  - The composer surface draws its 1px rim inside the box rather than as a border, so the page card pads 17px against the dialog card's 1px border plus 16px. The same suggestion measures the same in both (400×205 px for a two-line sentence).
  - Titles and reasons wrap instead of truncating.
  - A card that is on shows an **Enabled** badge everywhere; the card itself opens the routine. This replaces the dialog's **Enabled** button, which duplicated the card's own target, and Discover's **On** badge, whose English string is removed.
- `suggestion-list-view.tsx`: every suggestion card is the dialog's card width, 25rem (each of the 860px dialog's two columns).
  - The row fits as many cards as the pane has room for (`repeat(auto-fill, minmax(0, 25rem))`), then a narrow (8rem) **N more · In Discover** column. Discover fits as many to a row as it has room for. A pane too narrow for one card narrows it instead of overflowing.
  - The row still reads its card count from the grid's resolved columns. It starts at one card column, so a card is only mounted, and counted as shown, once the measurement before the first paint makes room for it. A template that isn't laid out yet (still `repeat(…)`, as under a hidden ancestor) counts nothing.
  - The more column is always reserved, so a row with exactly one card more than it fits beside that column shows **1 more** even where that card alone would have fit.
- `routine-suggestions-card.tsx`: the sidebar card uses the Email sidebar's **Accounts** card frame: `border-edge-button`, `bg-control`, `not-touch:elevated` and the shared `overlay-hover`. This replaces the inline gradient and its custom properties.
- Agent guide (`navigation.md`, `setup-cards.md`) updated to match.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routine-suggestions/views/suggestion-list-view.test.tsx`

## Prior art

_not recorded_
