---
pr: 6925
title: "fix(channels): clean up visual bugs with channel thead rails"
date: 2026-09-24
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): clean up visual bugs with channel thead rails

[#6925](https://github.com/macro-inc/macro/pull/6925), merged 2026-09-24.

## Symptom

Channel thread rails could continue past the last reply or appear at a parent message when starting a first reply in the unified composer.

## Root cause

The rail logic counted reply mode as an inline composer and did not consistently recognize the terminal reply avatar.

## Fix

`ChannelThread.tsx` distinguishes an inline reply input from the unified composer. `ThreadReplyList.tsx` ends the rail at the last reply avatar when no composer or footer continues it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
