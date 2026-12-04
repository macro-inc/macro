---
pr: 7209
title: "fix(calls): wait for each device permission before the next"
date: 2026-09-29
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/primitives/meeting-media.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-media.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(calls): wait for each device permission before the next

[#7209](https://github.com/macro-inc/macro/pull/7209), merged 2026-09-29.

## Symptom

The browser could queue camera and microphone permission prompts together.

## Root cause

A single `getUserMedia` call requested both devices.

## Fix

The call flow requests microphone permission first. It waits for the prompt to settle before requesting camera permission.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7188](https://github.com/macro-inc/macro/pull/7188): Earlier change addressing the same device permission ordering.
