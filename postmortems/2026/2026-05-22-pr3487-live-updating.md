---
pr: 3487
title: "fix(channels): live updating"
date: 2026-05-22
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/sync/SyncProvider.tsx"
severity: user-facing
source: enriched
---

# fix(channels): live updating

[#3487](https://github.com/macro-inc/macro/pull/3487), merged 2026-05-22.

## Symptom

Channel messages, reactions, attachments, or typing could fail to update live when the event payload was encoded as a JSON string.

## Root cause

In `queries/sync/SyncProvider.tsx`, the comms handlers received the websocket payload directly without parsing string payloads.

## Fix

The provider parses string payloads before invoking the handlers and forwards object payloads directly. It warns and skips the handler when parsing fails.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
