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
source: enriched
---

# fix(home): show the mention sender in channel thread rows

[#8366](https://github.com/macro-inc/macro/pull/8366), merged 2026-10-20.

## Symptom

A Home thread row for a channel mention could show the thread starter as the sender.

## Root cause

`HomeThreadTitle` in `HomeListEntity.tsx` used notification-sender attribution only for `channel_message_reply`.

## Fix

The sender branch also accepts `channel_mention`. The row uses the relevant notification sender in both cases.

## How it was found

A user reported that a mention row attributed the message to the thread starter.

## Prevention

`apps/web/src/features/home/components/home-press.test.tsx` covers newer mentions after an older reply for human, bot, self, and unnamed senders.

## Prior art

- [#7295](https://github.com/macro-inc/macro/pull/7295): Addressed bot sender attribution in Home reply notifications.
