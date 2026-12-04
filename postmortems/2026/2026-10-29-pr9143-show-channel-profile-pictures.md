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
source: backfilled
---

# fix(favorites): show channel profile pictures

[#9143](https://github.com/macro-inc/macro/pull/9143), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Channel favorites displayed a generic icon even when the channel had a profile picture, making them look different from regular channel rows.

## Fix

- Reuse `ChannelAvatar` for non-DM channel favorites so pictures and live picture changes match regular rows.
- Keep cached channel pictures visible when a background picture query rejects.
- Preserve the entity icon fallback for missing or failed pictures and the existing DM participant avatars.
- Document the behavior in the Favorites navigation guide.

[Before/after browser comparison](https://gab-dev.tail90e751.ts.net/favorite-channel-icons/) uses the real icon components with fixture data in an isolated browser harness.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/channel/tests/picture.test.tsx`

## Prior art

_not recorded_
