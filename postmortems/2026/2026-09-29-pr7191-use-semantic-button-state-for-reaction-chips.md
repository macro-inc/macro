---
pr: 7191
title: "fix(channel): use semantic button state for reaction chips"
date: 2026-09-29
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/ReactionChip.tsx"
  - "apps/web/src/features/channel/Message/tests/reactions.test.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): use semantic button state for reaction chips

[#7191](https://github.com/macro-inc/macro/pull/7191), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reaction chips for reactions you added used hardcoded black mixes with different percentages for light and dark modes. This bypassed the theme’s semantic interaction colors.

Set `aria-pressed` from reaction membership and let the shared `Button` apply its existing `overlay-active` and `text-ink` styles over `bg-control`. Remove the chip-specific color formulas and mode branching. The pressed treatment now follows the theme’s `active` token, including custom overrides, and exposes the toggle state to assistive technology.

Replace the hardcoded CSS assertion with coverage for current-user membership and reactive pressed-state updates.

Validation:
- Reaction suite: 10 tests passed.
- `just check` passed.
- Rendered the actual component and app CSS in a temporary browser fixture with Macro Light, Macro Dark, Flora, and a custom `active` override; verified computed colors, selecting/deselecting, disabled selection, mouse and keyboard activation. Removed the fixture afterward.

Follow-up to c584f05797840b252a516d89588cd7c98c8936ea (#7066).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/tests/reactions.test.tsx`

## Prior art

_not recorded_
