---
pr: 14221
title: "fix(teammate): hold a teammate's answer in its own TTS node, not by pausing LiveKit's output"
date: 2026-12-06
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/peer.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voiceLive.ts"
  - "packages/teammate/behavior/capabilities/calls/test/peer.test.ts"
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
severity: user-facing
source: written
---

# fix(teammate): hold a teammate's answer in its own TTS node, not by pausing LiveKit's output

[#14221](https://github.com/macro-inc/macro/pull/14221).

## Symptom

On dev, QA Teammate 3 called QA Teammate 2. QA Teammate 3 started thinking
of its answer 13 ms after QA Teammate 2's text arrived, as #14206 intended.
It then started speaking 1.2 s later, while QA Teammate 2 was still talking,
and the two talked over each other for about 6 s (trace `ca43022a…`).

## Root cause

#14206 held a finished answer by pausing LiveKit's audio output
(`output.audio.pause()`). Before LiveKit forwards a speech's audio, it calls
`reconcilePlayoutPause`. For a speech that can't be interrupted, that call
resumes the output. Peer answers are generated with `allowInterruptions:
false`, so every pause was undone at once. The unit tests covered the
protocol and the decisions, not LiveKit's playout.

## Fix

The agent's TTS node wraps a held answer in `heldUntil`. It reads the
frames from the start, so synthesis still runs ahead, and lets none out
until the other agent's `end`. LiveKit's output pause is no longer used.

## How it was found

Reading the spans of the third dev test call. The answering agent's
`agent_speaking` overlapped the other's, then the LiveKit source showed
where the pause was undone.

## Prevention

A test checks that a held answer is synthesized while held and that none
of it comes out early. Before relying on a framework control such as
pause, read where the framework itself calls it.

## Prior art

- #14206 introduced the hold, using the output pause.
- #14215 let data turns switch on in recorded calls. That fix is what
  exposed this bug.
