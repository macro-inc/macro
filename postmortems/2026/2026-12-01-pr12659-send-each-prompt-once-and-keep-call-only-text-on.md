---
pr: 12659
title: "fix(teammate): send each prompt once and keep call-only text on calls"
date: 2026-12-01
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/agent/claude.ts"
  - "packages/teammate/behavior/agent/test/claude.test.ts"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/guidance.md"
  - "packages/teammate/behavior/capabilities/calls/rules.md"
  - "packages/teammate/behavior/capabilities/calls/test/brain.test.ts"
  - "packages/teammate/behavior/capabilities/chat/reply.md"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/prompt.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/repository.md"
  - "packages/teammate/behavior/capabilities/heartbeat/test/tick.test.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/tick.md"
  - "packages/teammate/behavior/capabilities/heartbeat/tick.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: enriched
---

# fix(teammate): send each prompt once and keep call-only text on calls

[#12659](https://github.com/macro-inc/macro/pull/12659), merged 2026-12-01.

## Symptom

A reply could send the same conversation to the model twice, and call-only instructions appeared in unrelated wakes.

## Root cause

The prompt builder attached the event payload even when it was already in the request, and shared charter sections were not gated by the event type.

## Fix

Use `shownInRequest` to avoid repeating the payload. Scope call-only text and tools to call wakes and include repository recipes only where needed.

## How it was found

_not recorded_

## Prevention

Updated teammate prompt snapshots and cases in `behavior/prompt/test/prompts.test.ts`, `capabilities/calls/test/brain.test.ts`, and `capabilities/heartbeat/test/tick.test.ts`.

## Prior art

None found.
