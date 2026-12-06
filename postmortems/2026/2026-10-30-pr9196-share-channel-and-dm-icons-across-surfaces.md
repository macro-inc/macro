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
source: enriched
---

# fix(channels): share channel and DM icons across surfaces

[#9196](https://github.com/macro-inc/macro/pull/9196), merged 2026-10-30.

## Symptom

A favorited team channel showed a people icon while its ordinary row showed a hashtag.

## Root cause

Favorites, entity rows, and conversation headers made separate icon choices.

## Fix

Use the shared `ChannelIcon` in `features/channel/channel-icon.tsx` across the surfaces. Resolve channel pictures, human avatars, and bot personas in that renderer.

## How it was found

_not recorded_

## Prevention

`entity/tests/entity-icon.test.tsx` covers participant hydration and persona changes across the icon consumers.

## Prior art

- [#8930](https://github.com/macro-inc/macro/pull/8930): Preserved conversation avatars in detail breadcrumbs.
