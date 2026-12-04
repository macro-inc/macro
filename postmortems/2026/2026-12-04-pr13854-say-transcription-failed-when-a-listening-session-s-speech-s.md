---
pr: 13854
title: "fix(teammate): say transcription failed when a listening session's speech socket breaks"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/listening/DESIGN.md"
  - "packages/teammate/behavior/capabilities/listening/session.ts"
  - "packages/teammate/behavior/capabilities/listening/test/session.test.ts"
  - "packages/teammate/behavior/capabilities/listening/transcription-failed.md"
  - "packages/teammate/behavior/capabilities/listening/wake-ended.md"
  - "packages/teammate/behavior/capabilities/listening/wire.ts"
  - "postmortems/2026/2026-12-04-pr13854-say-transcription-failed-when-a-listening-session-s-speech-s.md"
severity: user-facing
source: written
---

# fix(teammate): say transcription failed when a listening session's speech socket breaks

[#13854](https://github.com/macro-inc/macro/pull/13854), merged 2026-12-04.

## Symptom

After a listening session whose speech socket failed, the agent was told "(no speech)" although people had talked.

## Root cause

The transcription failure was only logged (`hearing_failed`); the result and the end's wake had no way to say it.

## Fix

The result carries `transcription: ok | failed`; the end's wake says transcription failed and points at the recording; the span records `listening.transcription`.

## How it was found

Code reading (an audit of the teammate runtime).

## Prevention

`listening/test/session.test.ts`: a session whose hearing fails ends with `transcription: failed` and a wake that never says "(no speech)".

## Prior art

None found.
