---
pr: 13466
title: "fix(teammate): a call's brain reads its jobs, and hand-offs start at once"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/rules.md"
  - "packages/teammate/behavior/capabilities/calls/test/pi-brain.test.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: enriched
---

# fix(teammate): a call's brain reads its jobs, and hand-offs start at once

[#13466](https://github.com/macro-inc/macro/pull/13466), merged 2026-12-03.

## Symptom

An agent on a call could not reliably answer questions about an in-flight job and could tell its caller that a handoff must wait until the call ended.

## Root cause

`brain.ts` had no tool to read `work.inFlight`, and the handoff instructions still described the older after-call behavior.

## Fix

`brain.ts` adds `job_status` and reports that `hand_off` starts the job immediately. `calls/rules.md` matches that behavior, and `context/voice.ts` traces tool outcomes.

## How it was found

The PR body describes a mid-call status question that led to a timed-out shell command.

## Prevention

`calls/test/pi-brain.test.ts` covers job status and handoff behavior, and the prompt snapshot reflects the instructions.

## Prior art

- [#13450](https://github.com/macro-inc/macro/pull/13450): Adjusted the same call handoff workflow.
