---
pr: 7934
title: "fix(dictation): drop OpenAI copy and smooth the mobile volume meter"
date: 2026-10-14
area: "dictation"
crates:
  - "web"
paths:
  - "apps/web/src/features/dictation/browser/audio-recorder.test.ts"
  - "apps/web/src/features/dictation/browser/audio-recorder.ts"
  - "apps/web/src/features/dictation/core/recording.ts"
  - "apps/web/src/features/dictation/core/volume.ts"
  - "apps/web/src/features/dictation/primitives/create-recorded-dictation.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(dictation): drop OpenAI copy and smooth the mobile volume meter

[#7934](https://github.com/macro-inc/macro/pull/7934), merged 2026-10-14.

## Symptom

On mobile, the dictation volume bars stalled and then jumped. The composer also showed redundant transcription hints.

## Root cause

The meter sampled on `MediaRecorder` chunk callbacks, which iOS could deliver late and in bursts.

## Fix

The recorder samples levels on an independent 80 ms timer. `create-recorded-dictation.ts` simplifies the recording label and removes provider-specific hints.

## How it was found

_not recorded_

## Prevention

`features/dictation/browser/audio-recorder.test.ts` checks timer-driven metering and cleanup on stop or cancel.

## Prior art

None found.
