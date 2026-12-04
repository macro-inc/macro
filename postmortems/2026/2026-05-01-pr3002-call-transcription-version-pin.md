---
pr: 3002
title: "fix(call): call transcription version pin"
date: 2026-05-01
area: "call"
crates: []
paths:
  - "agents/transcription/requirements.txt"
  - "agents/transcription/transcriber.py"
severity: user-facing
source: enriched
---

# fix(call): call transcription version pin

[#3002](https://github.com/macro-inc/macro/pull/3002), merged 2026-05-01.

## Symptom

_not recorded_

## Root cause

`Transcriber` read word timestamp properties named `start` and `end` while the dependency version was unpinned.

## Fix

Pin the transcription agent's `livekit-agents[silero]` dependency to 1.5.7 in `agents/transcription/requirements.txt`. In `transcriber.py`, compute the word span using `start_time` and `end_time`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
