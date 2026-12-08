---
pr: 13153
title: "fix(teammate): a new agent always says hello in its owner's DM"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/heartbeat/schedules.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback-named.md"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback.md"
  - "packages/teammate/behavior/capabilities/identity/prompt.ts"
  - "packages/teammate/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/teammate/behavior/events/handlers/heartbeat.ts"
  - "packages/teammate/behavior/events/handlers/identity.ts"
severity: user-facing
source: enriched
---

# fix(teammate): a new agent always says hello in its owner's DM

[#13153](https://github.com/macro-inc/macro/pull/13153), merged 2026-12-02.

## Symptom

A new agent could complete its first scheduled wake without sending the owner's introduction, leaving the owner with no greeting.

## Root cause

The one-shot introduction completed without checking for a delivery receipt in the owner's conversation.

## Fix

`packages/teammate/behavior/capabilities/heartbeat/schedules.ts` records when an introduction owes a direct message. The handler requires a receipt before completing, schedules bounded retries, and uses the fixed introduction fallback if the model does not deliver.

## How it was found

_not recorded_

## Prevention

`heartbeat/test/handlers.test.ts` and `identity/test/identity.test.ts` cover the receipt-driven wake and introduction scheduling.

## Prior art

None found.
