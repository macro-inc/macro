---
pr: 312
title: "fix(teammate): record chat delivery receipts when sending voice samples"
date: 2026-12-08
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/chat/index.ts"
  - "packages/teammate/behavior/capabilities/chat/macro.ts"
  - "packages/teammate/behavior/capabilities/chat/outgoing.ts"
  - "packages/teammate/behavior/capabilities/chat/test/outgoing.test.ts"
  - "packages/teammate/behavior/capabilities/profile/context.ts"
  - "packages/teammate/behavior/capabilities/profile/index.ts"
  - "packages/teammate/behavior/capabilities/profile/test/profile.test.ts"
  - "packages/teammate/behavior/index.ts"
  - "packages/teammate/testing/chat.ts"
  - "postmortems/2026/2026-12-08-pr14851-record-chat-delivery-receipts-when-sending-voice-samples.md"
severity: user-facing
source: written
---

# fix(teammate): record chat delivery receipts when sending voice samples

[#312](https://github.com/macro-inc/macro-internal/pull/312).

## Symptom

When a teammate sent voice samples in response to a DM or channel message, `chat.turn` recorded `chat.turn.answered=false` and `chat.turn.delivery=none`, then enqueued an unanswered-rescue job that posted a second set of voice samples into the same conversation.

## Root cause

`profilePorts.sendSamples` in `packages/teammate/behavior/capabilities/profile/context.ts` called `macro.channels.byId(channelId).send(text, { audio })` directly on the raw Macro SDK client, bypassing `chat.send` (its `recordOutgoing` and `observeOutgoing` wrappers) and chat's wake delivery receipts (`answerOnce` and `receipts.record`). Because no receipt was filed under the wake id, `replyTurn` treated the turn as silent and triggered an unanswered rescue.

## Fix

Extended `Chat['send']` (and `sdkChat`, `observeOutgoing`, `recordOutgoing`, and `fakeChat`) to accept optional `audio` clips, extracted a shared `deliverPost` helper in `capabilities/chat/index.ts` used by both `postMessage` and `sendVoiceSamples`, and narrowed `profilePorts` to `voiceSamples` (fetching WAV bytes only) so `sendVoiceSamples` posts through `deliverPost` and `context.chat.send`.

## How it was found

Observed duplicate voice sample messages and `chat.turn` traces showing `chat.turn.answered=false` and `chat.turn.delivery=none` after a wake called `sendVoiceSamples`.

## Prevention

`profile.test.ts` runs `sendVoiceSamples` inside `replyTurn` over real `receipts` and asserts `chat.turn.answered=true`, `chat.turn.delivery='posted'`, and no rescue enqueued, plus verifies `answerOnce` claiming and unclaiming on send failure. `outgoing.test.ts` pins audio forwarding through `observeOutgoing` and `recordOutgoing`.

## Prior art

- [#14379](https://github.com/macro-inc/macro/pull/14379) `postmortems/2026/2026-12-06-pr14379-one-owner-dm-per-mail-turn-with-no-internal-message-ids.md`: fixed the same missing-receipt class of bug when `confirmWithPeople` posted approval cards without filing a wake receipt, noting that any capability posting for a wake must file a receipt or handlers treat it as silence.
- [#13543](https://github.com/macro-inc/macro/pull/13543): introduced `sendVoiceSamples` using a direct `macro.channels.byId().send()` call without chat receipts.
