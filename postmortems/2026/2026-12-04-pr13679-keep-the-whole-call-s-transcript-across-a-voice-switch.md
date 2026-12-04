---
pr: 13679
title: "fix(teammate): keep the whole call's transcript across a voice switch"
date: 2026-12-04
area: "teammate"
crates:
  - "packages/teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/config.ts"
  - "packages/teammate/behavior/capabilities/calls/join.ts"
  - "packages/teammate/behavior/capabilities/calls/test/join.test.ts"
severity: user-facing
source: written
---

# fix(teammate): keep the whole call's transcript across a voice switch

[#13679](https://github.com/macro-inc/macro/pull/13679), merged 2026-12-04.

## Symptom

After a teammate changed its voice mid-call, the transcript page it saved for
the call started at the switch. Everything said before was missing whenever
Macro had no transcript of its own for the call.

## Root cause

A voice switch leaves the call and rejoins it as a new join process (#13638).
The leaving join skips recording, so only the join that ends the call records
it. But each join keeps what was said in its own memory, so the rejoin's
record held only its half.

## Fix

The leaving join writes what was said to the call's `carried.json`. The
rejoin starts from that file and then removes it.

## How it was found

A QA pass of teammate calls on dev.

## Prevention

A join test switches voice with lines on both sides of the rejoin and checks
the record holds all of them, in order, once.

## Prior art

None found with the same cause. #13551 added the per-join recording this
fixes. Postmortem `2026-12-03-pr13439-put-a-call-back-to-stopped-when-its-recording.md`
is the nearest relative: call state split across parts has to be carried as
one.
