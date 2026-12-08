---
pr: 13455
title: "fix(teammate): leave a call as soon as the last person does"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/capabilities/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/join.ts"
  - "packages/teammate/behavior/capabilities/calls/test/join.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): leave a call as soon as the last person does

[#13455](https://github.com/macro-inc/macro/pull/13455), merged 2026-12-03.

## Symptom

An agent teammate could sit alone on a call for 30 seconds after the last person left.

## Root cause

`calls/join.ts` waited 30 seconds for `aloneMs` and checked the condition once a second.

## Fix

The leave delay is 1.5 seconds to allow a brief reconnect, and the join loop checks every 250 milliseconds. The agent gives its call seat back after the last participant leaves.

## How it was found

_not recorded_

## Prevention

`packages/teammate/behavior/capabilities/calls/test/join.test.ts` checks the leave result and seat release after a participant joins and leaves.

## Prior art

None found.
