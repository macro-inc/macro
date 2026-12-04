---
pr: 1950
title: "fix[new-channels]: message spacing"
date: 2026-03-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/channel/Message/Layout.tsx"
  - "js/app/packages/channel/Thread/ThreadRepliesContainer.tsx"
severity: user-facing
source: enriched
---

# fix[new-channels]: message spacing

[#1950](https://github.com/macro-inc/macro/pull/1950), merged 2026-03-13.

## Symptom

Grouped channel messages had excess vertical spacing.

## Root cause

`Message/Layout.tsx` gave every message vertical padding. `GroupedMessageLayout` added more padding and a content margin.

## Fix

`js/app/packages/channel/Message/Layout.tsx` uses horizontal padding only. `ChannelMessage.tsx` sets top padding for regular messages and removes the extra grouped-message spacing, while `ThreadRepliesContainer.tsx` sets vertical padding around replies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
