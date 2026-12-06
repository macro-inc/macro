---
pr: 14292
title: "fix(teammate): a teammate's goodbye says it is hanging up before it plays"
date: 2026-12-06
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/session.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voiceLive.ts"
  - "packages/teammate/behavior/capabilities/calls/test/session.test.ts"
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
severity: user-facing
source: written
---

# fix(teammate): a teammate's goodbye says it is hanging up before it plays

[#14292](https://github.com/macro-inc/macro/pull/14292).

## Symptom

On dev, QA Teammate 2 said goodbye on a call and hung up. QA Teammate 3
answered the goodbye anyway and was cut off mid-reply when QA Teammate 2
left.

## Root cause

The brain's `hang_up` tool ran about a second after the goodbye had
finished playing. By then the goodbye's `text` and `end` had gone out
without `done`, because `leaving` is set only when `hang_up` runs. The other
agent saw an ordinary turn and answered it.

## Fix

The reply stream already sees the `hang_up` tool start while the brain is
composing (it flushes the goodbye there). It now reports that start with
the finished text. The session marks itself leaving, so the goodbye's
`text` and `end` both carry `done`.

## How it was found

Spans of the sixth dev test call. The callee's `call.brain.tool hang_up`
started after its last `call.turn` ended, and the caller's next turn began
1 ms after that turn and ended interrupted.

## Prevention

A test that a goodbye before `hang_up` finishes as done. Any flag that a
turn's message carries has to be known when the message is sent, not when
the tool that sets it finally runs.

## Prior art

- #13473 added `done` on the last turn.
- #14206 moved a turn's text earlier. That made `done` from `hang_up` arrive
  too late, the same way it already did at playout end.
