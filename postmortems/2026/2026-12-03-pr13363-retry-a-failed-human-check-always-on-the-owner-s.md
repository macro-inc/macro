---
pr: 13363
title: "fix(teammate): retry a failed human check, always on the owner's word, and wake on every hand-back"
date: 2026-12-03
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "docs/design/agent-screen.md"
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/config.ts"
  - "packages/teammate/behavior/capabilities/captcha/context.ts"
  - "packages/teammate/behavior/capabilities/captcha/fallback.ts"
  - "packages/teammate/behavior/capabilities/captcha/guidance.md"
  - "packages/teammate/behavior/capabilities/captcha/hand-off.md"
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
  - "packages/teammate/behavior/capabilities/captcha/retry.md"
  - "packages/teammate/behavior/capabilities/captcha/test/__snapshots__/handoff.test.ts.snap"
  - "packages/teammate/behavior/capabilities/captcha/test/fallback.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/handoff.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/tries.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/tries.ts"
  - "packages/teammate/behavior/capabilities/captcha/why-too-many-tries.md"
  - "packages/teammate/behavior/capabilities/screen/config.ts"
  - "packages/teammate/behavior/capabilities/screen/context.ts"
  - "packages/teammate/behavior/capabilities/screen/control.ts"
  - "packages/teammate/behavior/capabilities/screen/returned-asked.md"
  - "packages/teammate/behavior/capabilities/screen/returned-carry-on.md"
  - "packages/teammate/behavior/capabilities/screen/returned-nothing.md"
  - "packages/teammate/behavior/capabilities/screen/returned-refused.md"
  - "packages/teammate/behavior/capabilities/screen/returned-wake.md"
  - "packages/teammate/behavior/capabilities/screen/test/control.test.ts"
  - "packages/teammate/behavior/capabilities/screen/test/events.test.ts"
  - "packages/teammate/behavior/capabilities/screen/wake.ts"
  - "packages/teammate/behavior/events/handlers/screen.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/eval/world/captcha.ts"
severity: user-facing
source: enriched
---

# fix(teammate): retry a failed human check, always on the owner's word, and wake on every hand-back

[#13363](https://github.com/macro-inc/macro/pull/13363), merged 2026-12-03.

## Symptom

An agent that asked its owner to complete a human check could stay idle after the owner handed back the screen.

## Root cause

The return-of-control handler woke the agent only if the takeover had blocked an agent step. A handoff requested by the agent did not necessarily block one.

## Fix

The screen capability wakes the agent once on every hand-back and tells it that control returned. The human-check flow can therefore resume after the owner intervenes.

## How it was found

_not recorded_

## Prevention

`packages/teammate/behavior/capabilities/screen/test/control.test.ts` and `events.test.ts` cover the hand-back wake.

## Prior art

None found.
