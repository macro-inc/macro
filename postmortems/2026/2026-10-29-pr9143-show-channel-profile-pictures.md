---
pr: 9143
title: "fix(favorites): show channel profile pictures"
date: 2026-10-29
area: "favorites"
crates:
  - "web"
paths:
  - "apps/web/src/features/favorites/FavoriteIcon.tsx"
  - "apps/web/src/lib/queries/channel/picture.ts"
  - "apps/web/src/lib/queries/channel/tests/picture.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(favorites): show channel profile pictures

[#9143](https://github.com/macro-inc/macro/pull/9143), merged 2026-10-29.

## Symptom

Channel favorites used a generic icon even when the channel had a picture.

## Root cause

`FavoriteIcon.tsx` fell through to a generic entity icon for non-DM channels.

## Fix

Render non-DM favorites with `ChannelAvatar` and retain cached pictures during refresh failures. Use the existing fallback when a picture is unavailable.

## How it was found

_not recorded_

## Prevention

Cover picture query failures in `apps/web/src/lib/queries/channel/tests/picture.test.tsx`.

## Prior art

None found.
