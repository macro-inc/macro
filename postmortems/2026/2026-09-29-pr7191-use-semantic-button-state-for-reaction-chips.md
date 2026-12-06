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
source: enriched
---

# fix(channel): use semantic button state for reaction chips

[#7191](https://github.com/macro-inc/macro/pull/7191), merged 2026-09-29.

## Symptom

A selected reaction chip used fixed colors that could ignore the active color in a
custom theme.

## Root cause

 `ReactionChip` used hardcoded black color mixes for light and dark themes and did not
expose its pressed state.

## Fix

`apps/web/src/features/channel/Message/ReactionChip.tsx` sets `aria-pressed` from
reaction membership. The shared button supplies the theme's semantic pressed style.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Message/tests/reactions.test.tsx` checks pressed state
for the current user's reactions and updates it when membership changes.

## Prior art

- [#7066](https://github.com/macro-inc/macro/pull/7066): Introduces the reaction styling this change follows up on.
