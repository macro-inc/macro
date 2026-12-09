---
pr: 14215
title: "fix(teammate): a recorded call's transcriber never keeps teammates off data turns"
date: 2026-12-06
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/peer.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voiceLive.ts"
  - "packages/teammate/behavior/capabilities/calls/test/peer.test.ts"
severity: user-facing
source: written
---

# fix(teammate): a recorded call's transcriber never keeps teammates off data turns

[#14215](https://github.com/macro-inc/macro/pull/14215).

## Symptom

In the dev test of #14206, two teammates on a call answered each other
about 1.0 s after the other stopped. `call.turn.ahead_ms` was 14 to 18 ms,
so neither had thought while the other spoke. The answering agent's
session also kept detecting speech by VAD during the other's replies.

## Root cause

Recording was on for the call, so Macro dispatched its transcription agent
(a LiveKit agent participant) and started the recorder
(`dispatch_transcription_agent` and `start_meeting_recording` spans during
the call). `peerTurns` required every other participant to be a teammate
that had sent a turn. The transcriber never is, so manual turns never
switched on. The early `text` only goes out in manual mode, so each reply's
text went out only after it played, together with its `end`. The `done`
check counted the transcriber as another participant, so the remaining
agent was never told its call was over.

## Fix

`talking()` leaves the call's services (LiveKit agent and egress
participants) out of who is in the conversation. `peerTurns`, `agentsOnly`
and the `done` check all use it.

## How it was found

Reading the `call.turn` and session spans of the dev test call. The
answering side had `user_speaking`/`eou_wait` spans during the other's
reply, which manual turns don't produce, and the call service's spans showed
the transcription agent being dispatched.

## Prevention

A peer test puts a transcriber beside a teammate. More broadly, a rule about
"everyone in the room" must say who counts: the call's own machinery is in
the room on every recorded call.

## Prior art

- #13473 added data-channel turns with the same `peerTurns` rule. The Dec 4
  dev call it was measured on was probably recorded too, which is why its
  turns stayed about 2 s.
- #14206 added thinking while the other speaks, on top of the same rule.
