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
source: backfilled
---

# fix(calls): prevent repeated local call sounds

[#11908](https://github.com/macro-inc/macro/pull/11908), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Local call audio has two reproducible ringing lifecycle defects: repeated start events immediately restart the phrase and renew its deadline, and delayed starts can resume ringing after an answer, decline, or end resolution. An answer on another device does not change the local joined predicate, so the latter can ring alongside an already joined call.

Participation cues already ignore transport reconnects and deduplicate identical visits, but distinct visit IDs can schedule overlapping chimes without a playback bound. The exact source of constant beeping in a live session remains unconfirmed; these changes address the reproduced paths without changing media transport.

## Fix

- Keep duplicate incoming-call starts on the original ringer and deadline; retain expiry and terminal resolutions in the existing cross-tab silence state. Let ring coordination own the deadline and joined-state checks.
- Suppress late system alerts after answer/decline/end, cancel notifications still waiting for caller names, and reject stale starts that restore ended-call cache entries. Preserve active-call badges for calls that remain live.
- Coalesce participation cues within 1.5 seconds, retain suppressed-event deduplication, and preserve silent recovery and local/program participant filtering.
- Record local cue kind/count and opaque ring call IDs through the existing tracing facade, with remote playback connected to its presence receive span. Ring traces explicitly record scheduling and audio-context state rather than claiming audible playback.
- Add regression coverage for duplicate ringing, late starts after terminal resolutions, distinct-visit bursts, and LiveKit roster/reconnect behavior.
- Update the call walkthrough and web guidance with the playback policy.
- Repair a pre-existing removed provider import in the backend-free composer fixture so the web typecheck passes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/browser-test/new-conversation.tsx`
- `apps/web/src/features/channel/Call/tests/call-presence.test.ts`
- `apps/web/src/features/channel/Call/tests/call-sounds.test.ts`
- `apps/web/src/features/channel/Call/tests/call-started-notifier.test.ts`
- `apps/web/src/features/channel/Call/tests/ring-coordination.test.ts`

## Prior art

_not recorded_
