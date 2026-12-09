---
pr: 13681
title: "fix(teammate): record a call whose voice-switch rejoin never came back"
date: 2026-12-04
area: "teammate"
crates:
  - "packages/teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/context.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/join.ts"
  - "packages/teammate/behavior/capabilities/calls/test/watch.test.ts"
  - "packages/teammate/behavior/capabilities/calls/watch.ts"
severity: user-facing
source: written
---

# fix(teammate): record a call whose voice-switch rejoin never came back

[#13681](https://github.com/macro-inc/macro/pull/13681), merged 2026-12-04.

## Symptom

A call a teammate left to change its voice could end with no saved transcript,
summary or appraisal. This happened when the rejoin never got back in.

## Root cause

The join that leaves for a new voice skips recording and hands what was said
to the rejoin through `carried.json` (#13679). Only a join started as the
rejoin read that file. When the rejoin never started, kept failing (a retry is
not started as a rejoin), or the call ended first, nobody recorded the call.

## Fix

The watcher remembers the calls a join left for a new voice. Once no join of a
call runs, and the call is over or 60 s have passed, the watcher records the
carried lines as the last join would have, then removes the file. Any later
join of the call also reads the file.

## How it was found

Code reading of #13679's leave-and-rejoin path, during its audit.

## Prevention

Three watcher tests: a call that ends before the rejoin; a live call past the
60 s wait; and a rejoin that came back, which leaves nothing to record twice.

## Prior art

#13679, the same day: it carried the transcript across the rejoin but assumed
the rejoin happens. When state passes from one process to the next, the case
where the next never comes needs an owner too.
