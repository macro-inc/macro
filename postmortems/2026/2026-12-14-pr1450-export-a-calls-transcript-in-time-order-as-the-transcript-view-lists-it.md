---
pr: 1450
title: "fix(call): export a call's transcript in time order, as the transcript view lists it"
date: 2026-12-14
area: "call"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/core/transcript-text.ts"
  - "apps/web/src/features/block-call/core/transcript-text.test.ts"
severity: user-facing
source: written
---

# fix(call): export a call's transcript in time order, as the transcript view lists it

[#1450](https://github.com/macro-inc/macro-internal/pull/1450).

## Symptom

Copy transcript and Download transcript on a saved call listed some lines out of time order (0:02, 0:07, 0:04), while the call's transcript view listed them 0:02, 0:04, 0:07.

## Root cause

`formatCallTranscript` sorted segments by `sequenceNum`. The transcript view sorts its rows by playback time, and a call's sequence numbers don't always follow the segments' start times.

## Fix

Sort the exported segments by start time, with `sequenceNum` only as a tiebreak; segments without a parseable start time go last.

## How it was found

An automated QA run of the feature's PR on dev compared the exported text with the transcript view.

## Prevention

A unit test with sequence numbers out of time order in `transcript-text.test.ts`.

## Prior art

None found: the export was added in #1438 the same day.
