---
pr: 2814
title: "fix(channels): prevent optimistic inserts mid page"
date: 2026-04-23
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/channel-messages.ts"
  - "js/app/packages/queries/channel/message.ts"
  - "js/app/packages/queries/channel/reaction.ts"
severity: user-facing
source: enriched
---

# fix(channels): prevent optimistic inserts mid page

[#2814](https://github.com/macro-inc/macro/pull/2814), merged 2026-04-23.

## Symptom

An optimistic channel send could insert a message into a historical page, and overlapping pages could yield duplicate messages.

## Root cause

In `queries/channel/channel-messages.ts`, the insert helper assumed the newest loaded page was the channel's newest page. `createMessageIndex` iterated pages without deduplicating IDs.

## Fix

Skip optimistic insertion when the newest loaded page has a previous cursor and deduplicate messages by ID in the index. Update the message and reaction mutations to target the channel message query prefix.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
