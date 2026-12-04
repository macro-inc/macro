---
pr: 9196
title: "fix(channels): share channel and DM icons across surfaces"
date: 2026-10-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/channel-icon.tsx"
  - "apps/web/src/features/channel/components/ChannelTopIcon.tsx"
  - "apps/web/src/features/entity/extractors/entity-icon.tsx"
  - "apps/web/src/features/entity/tests/entity-icon.test.tsx"
  - "apps/web/src/features/favorites/FavoriteIcon.tsx"
  - "apps/web/src/lib/utils/favorites.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): share channel and DM icons across surfaces

[#9196](https://github.com/macro-inc/macro/pull/9196), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Favorited team channels showed a people icon while regular channel rows showed a hashtag. Favorites, rows, and headers had separate channel and DM icon decisions, allowing them to drift.

## Fix

- Share one ChannelIcon renderer across Favorites, entity rows, and conversation headers.
- Use channel pictures or hashtag fallbacks for non-DMs, participant avatars for human and self-DMs, and persona avatars for bot DMs.
- Remove the separate Favorites DM recipient lookup and preserve each surface's sizing and interaction behavior.
- Cover participant hydration and persona changes across all three surfaces, and update the channel guidance.

Local browser comparison with sample identity data and avatar images:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/tests/entity-icon.test.tsx`

## Prior art

_not recorded_
