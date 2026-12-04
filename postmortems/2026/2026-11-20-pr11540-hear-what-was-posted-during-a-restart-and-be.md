---
pr: 11540
title: "fix(starter-agent): hear what was posted during a restart, and be healthy only once listening"
date: 2026-11-20
area: "starter-agent"
crates:
  - "muppet"
  - "sdk"
  - "sdk-mcp"
  - "starter-agent"
paths:
  - "packages/muppet/utilities/macro/chat/index.ts"
  - "packages/muppet/utilities/macro/chat/test/incoming.test.ts"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/starter-agent/ENGINEERING.md"
  - "packages/starter-agent/behavior/capabilities/chat/DESIGN.md"
  - "packages/starter-agent/behavior/capabilities/chat/context.ts"
  - "packages/starter-agent/behavior/capabilities/chat/history.ts"
  - "packages/starter-agent/behavior/capabilities/chat/macro.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/incoming.test.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/listener.test.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/queue.test.ts"
  - "packages/starter-agent/behavior/capabilities/heartbeat/restart.ts"
  - "packages/starter-agent/behavior/capabilities/heartbeat/test/restart.test.ts"
  - "packages/starter-agent/behavior/capabilities/people/test/wiring.test.ts"
  - "packages/starter-agent/behavior/events/handlers/chat.ts"
  - "packages/starter-agent/behavior/events/sources/chat.ts"
  - "packages/starter-agent/cli.ts"
severity: user-facing
source: backfilled
---

# fix(starter-agent): hear what was posted during a restart, and be healthy only once listening

[#11540](https://github.com/macro-inc/macro/pull/11540), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The starter agent hears chat through one live event stream, which has no lasting replay. Every message posted while the agent restarts (after a land, a crash) or while the stream reconnects is never seen. And a boot counts as healthy before it can hear anything, so a land that breaks chat becomes the last-good commit and the rollback never fires.

The events service replays the events after a client's `Last-Event-ID`, but only for 120 s (4096 events), per process, and it never says when a gap was longer. So resuming can't be relied on alone, and the agent also reads history after every gap.

## Fix

- **SDK:** `channels.activeSince(after)` lists the channels whose latest message or reply is at or after an instant, the most recently active first, from the channel list, reading no messages.
- **Cursor:** the agent's chat keeps `state/run/chat/stream-cursor.json`: the last event received, and an instant no later than the oldest message received but not yet recorded. The listener says when it has recorded a message (`chat.handled`), so a restart with a backlog reads it again. Writes go one at a time, of the latest cursor. A first start records one when the stream opens. A cursor that can't be read reads the whole day, and the span says so.
- **Resume:** after a restart the stream resumes from the stored event (`listen({ resume, onEventId })`, from #11308).
- **Catch-up:** each time the stream opens after a gap, it reads the channels active since the cursor. It starts a minute before the cursor and goes back a day at most, reading at most 50 channels (DMs first, then the most recently active) and 200 roots each (the newest), each root's replies included. A cap hit is counted on the span. Each catch-up waits a random 0–5 s first, so agents restarted together don't all read at once. A root deleted in the gap is skipped. The read happens after the open, so nothing posted in between is missed by both paths. A drop during a catch-up gets another pass. The counts go on an `agent.chat.catch_up` span.
- **muppet:** its catch-up after a dropped stream (#11308) now reads only the channels active since the drop (`activeSince`).
- **Failures during a catch-up:** only what the agent can't read (403/404) is skipped; any other error fails the pass, which retries from the same gap, so a backend coming back after a deploy loses nothing.
- **Duplicates:** a message both replayed and caught up is delivered once, and one already in history isn't judged again. A message for the agent is queued before it is recorded, and waiting messages restored at boot are recorded, so a stop between the two never answers one twice (`history.recorded`, from ids kept in memory per channel).
- **Health:** a boot is healthy only once chat's stream is open and a round trip to Macro worked; the round trip is retried while the stream is open. One that can't do this within 3 minutes exits as a failed boot, which the launcher counts toward its rollback.
- **Docs:** chat's `DESIGN.md` and `ENGINEERING.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/muppet/utilities/macro/chat/test/incoming.test.ts`
- `packages/sdk/src/entities/channels/namespace.test.ts`
- `packages/starter-agent/behavior/capabilities/chat/test/incoming.test.ts`
- `packages/starter-agent/behavior/capabilities/chat/test/listener.test.ts`
- `packages/starter-agent/behavior/capabilities/chat/test/queue.test.ts`
- `packages/starter-agent/behavior/capabilities/heartbeat/test/restart.test.ts`
- `packages/starter-agent/behavior/capabilities/people/test/wiring.test.ts`

## Prior art

_not recorded_
