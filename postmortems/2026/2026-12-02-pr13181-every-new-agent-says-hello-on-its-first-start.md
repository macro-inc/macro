---
pr: 13181
title: "fix(teammate): every new agent says hello on its first start, described or not"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/heartbeat/schedules.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback-known-named.md"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback-known.md"
  - "packages/teammate/behavior/capabilities/identity/introduce-known.md"
  - "packages/teammate/behavior/capabilities/identity/prompt.ts"
  - "packages/teammate/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/teammate/behavior/events/handlers/heartbeat.ts"
  - "packages/teammate/behavior/events/handlers/identity.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/eval/fixtures/work.ts"
severity: user-facing
source: enriched
---

# fix(teammate): every new agent says hello on its first start, described or not

[#13181](https://github.com/macro-inc/macro/pull/13181), merged 2026-12-02.

## Symptom

A new agent invited with a role or personality could fail to send its first greeting.

## Root cause

The presence of a configured identity skipped the introduction wake, while the introduced marker was written anyway.

## Fix

`ensureIntroduction` schedules the wake for both described and undescribed new agents and selects the appropriate prompt. The heartbeat handler writes the marker after delivery and reuses any pending schedule across restarts.

## How it was found

A preview setup trace and schedule inspection showed that introduction completed without scheduling a wake.

## Prevention

The identity and heartbeat tests cover both first-start paths and delivery handling in `packages/teammate/behavior/capabilities/identity/test/identity.test.ts` and `packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts`.

## Prior art

- [#13153](https://github.com/macro-inc/macro/pull/13153): Added the first-start greeting that skipped described agents.
