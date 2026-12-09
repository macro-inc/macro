---
pr: 13359
title: "fix(channel): no unread pill over the latest lines"
date: 2026-12-03
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/UnreadNotificationsOverlay.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-unread-navigation.ts"
  - "apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts"
  - "apps/web/src/features/channel/Channel/unread-thread-navigation.ts"
severity: user-facing
source: enriched
---

# fix(channel): no unread pill over the latest lines

[#13359](https://github.com/macro-inc/macro/pull/13359), merged 2026-12-03.

## Symptom

At the bottom of a DM, an unread pill could point down at nothing and cover the latest message.

## Root cause

The unread thread geometry treated disclosure content extending slightly below the composer as a below-viewport target even at the end of the timeline.

## Fix

Suppress downward pills when the list is near bottom and there is no newer page. Reserve end inset space in `Channel.tsx` while a valid downward pill is visible.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts` and `create-channel-unread-navigation.test.tsx` cover latest-state direction and navigation.

## Prior art

- [#7827](https://github.com/macro-inc/macro/pull/7827): It changed the channel's unread notification pill.
