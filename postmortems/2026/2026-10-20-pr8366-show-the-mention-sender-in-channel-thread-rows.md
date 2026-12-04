---
pr: 8366
title: "fix(home): show the mention sender in channel thread rows"
date: 2026-10-20
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/home/components/home-press.test.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(home): show the mention sender in channel thread rows

[#8366](https://github.com/macro-inc/macro/pull/8366), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

A reply that @-mentions the viewer opens correctly from Home but shows the thread starter as its sender. In the reported case, Julia's mention appeared as “Valentina in #bug-reports” because the title only recognized ordinary reply notifications.

## Fix

- Use the notification sender for `channel_mention` as well as `channel_message_reply`.
- Cover a mention arriving after an older reply for human, bot, current-user, and unnamed senders.
- Document sender attribution and the verification steps in the Home guide.

Before/after browser evidence using the actual components with in-memory notification data (tailnet access required): [desktop](http://100.118.55.19:8721/desktop.png), [390px touch](http://100.118.55.19:8721/mobile.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/home-press.test.tsx`

## Prior art

_not recorded_
