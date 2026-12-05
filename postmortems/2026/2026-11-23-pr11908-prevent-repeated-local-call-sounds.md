---
pr: 11908
title: "fix(calls): prevent repeated local call sounds"
date: 2026-11-23
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/browser-test/new-conversation.tsx"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/channel/Call/call-presence.ts"
  - "apps/web/src/features/channel/Call/call-sound-player.ts"
  - "apps/web/src/features/channel/Call/primitives/call-sounds.ts"
  - "apps/web/src/features/channel/Call/ring-coordination.ts"
  - "apps/web/src/features/channel/Call/tests/call-presence.test.ts"
  - "apps/web/src/features/channel/Call/tests/call-sounds.test.ts"
  - "apps/web/src/features/channel/Call/tests/call-started-notifier.test.ts"
  - "apps/web/src/features/channel/Call/tests/ring-coordination.test.ts"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: enriched
---

# fix(calls): prevent repeated local call sounds

[#11908](https://github.com/macro-inc/macro/pull/11908), merged 2026-11-23.

## Symptom

Duplicate incoming call starts could replay ringing and renew its deadline. Delayed starts could restart it after resolution, and rapid participant cues could overlap.

## Root cause

The start handler restarted an existing ringer and did not consistently remember terminal states. Independent visit cues lacked a burst interval.

## Fix

`CallStartedNotifier.tsx` retains existing ringers and records terminal or expired calls in cross-tab silence state. Participation cues coalesce bursts without queuing suppressed sounds.

## How it was found

Repeated starts, late resolved-call events, and overlapping cues were reproduced.

## Prevention

`apps/web/src/features/channel/Call/tests/call-started-notifier.test.ts` covers duplicate and late starts. `call-presence.test.ts` and `call-sounds.test.ts` cover visit cues and sound coalescing.

## Prior art

- [#5651](https://github.com/macro-inc/macro/pull/5651): introduced cross-tab coordination for incoming ringers.
