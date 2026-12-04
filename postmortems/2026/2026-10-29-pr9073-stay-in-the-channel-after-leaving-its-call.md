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
source: enriched
---

# fix(calls): stay in the channel after leaving its call

[#9073](https://github.com/macro-inc/macro/pull/9073), merged 2026-10-29.

## Symptom

Leaving a call from a channel's Call tab opened the call record if the hangup ended it.

## Root cause

The channel tab reused the explicit meeting exit navigation based on the server's `callEnded` result.

## Fix

Remove exit navigation from the Call tab's leave action. The tab switch returns the user to Messages in the same channel.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/channel/Call/tests/call-exit-navigation.test.tsx`.

## Prior art

- [#8305](https://github.com/macro-inc/macro/pull/8305): added navigation to the call record on call end.
