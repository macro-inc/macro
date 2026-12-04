---
pr: 9073
title: "fix(calls): stay in the channel after leaving its call"
date: 2026-10-29
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/features/channel/Call/tests/call-exit-navigation.test.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): stay in the channel after leaving its call

[#9073](https://github.com/macro-inc/macro/pull/9073), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Leaving a channel call from its Call tab opened the call record whenever the
hangup ended the call, pulling the user away from the channel they were in.

## Fix

- The Call tab's leave no longer navigates; the existing tab switch returns to
  Messages in the same channel whether or not the call ended.
- The meeting page keeps its server-confirmed exit destinations.
- Update the call navigation notes in the web guide and calls agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-exit-navigation.test.tsx`

## Prior art

_not recorded_
