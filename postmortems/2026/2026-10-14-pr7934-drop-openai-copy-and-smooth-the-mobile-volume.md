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
source: backfilled
---

# fix(dictation): drop OpenAI copy and smooth the mobile volume meter

[#7934](https://github.com/macro-inc/macro/pull/7934), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Whisper dictation looked odd on mobile: OpenAI-branded hint text appeared under the composer, and the volume timeline was slow and stuttery.

- Removes "Transcribing with OpenAI…" and "Select the checkmark to transcribe with OpenAI." from the feedback line. The panel already shows **Finishing…** / **Ready**. Only the recording limit and failures still show a message.
- Microphone label is now **Start dictation** (was "Start dictation with OpenAI Whisper").
- The volume meter is sampled on its own fixed timer (every 80ms) instead of once per `MediaRecorder` chunk (requested every 200ms). iOS Safari delivers chunks late and in bursts, so the bars used to stall and then jump. Chunk cadence for the upload stays at 200ms.
- Updated `docs/AGENT_GUIDE/ai-chat.md` to match.

## How it was found

_not recorded_

## Prevention

- `bun run test src/features/dictation` (25 passing, with new tests for timer-driven metering and stopping it on stop and cancel)
- `bun run check` (graphql/dynamic-ui schema checks, type-check, biome)
- `just check`



<div><a href="https://cursor.com/agents/bc-0a2aef04-e3fe-4143-8ad6-3c5652a75b47?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0a2aef04-e3fe-4143-8ad6-3c5652a75b47&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
