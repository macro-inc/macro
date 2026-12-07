---
pr: 14238
title: "fix(teammate): a teammate's opening line reaches the other by data from its first word"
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

# fix(teammate): a teammate's opening line reaches the other by data from its first word

[#14238](https://github.com/macro-inc/macro/pull/14238).

## Symptom

On dev, QA Teammate 3 called QA Teammate 2 and stayed on for over a minute.
After the opening line, neither teammate said anything else.

## Root cause

A placed call's opening is a fixed line (`say`). Its text went out only once
it had played, together with its `end`. Until then, the callee wasn't in
data-turn mode. It heard the opening by speech and started a reply while the
caller was still talking. LiveKit held that reply as a false interruption
because it still heard the caller. When the caller's text arrived, the
callee was "thinking", so the text counted as a collision, and the callee
kept its own reply. That reply was then cut off. The caller's line was set
aside by the callee and never answered by either side.

## Fix

A fixed line said with only agents on the call sends its text as it starts.
`answerNext` answers a text a collision set aside when the reply that won is
cut off.

## How it was found

Spans of the fourth dev test call. The callee's `user_speaking`, `llm_node`
and `tts_node` spans ran during the caller's opening, its `agent_turn` ended
without `agent_speaking`, and after that neither side had a `call.turn`.

## Prevention

A test for `answerNext`. The general lesson: every line an agent says, not
only the brain's replies, must announce itself by data before it plays.
Otherwise the other agent falls back to listening.

## Prior art

- #14206: think while the other speaks. It covered replies, not fixed lines.
- #14215 and #14221: the earlier fixes from this series of dev calls.
