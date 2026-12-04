---
pr: 12716
title: "fix(teammate): say when a captcha solve starts and how it went"
date: 2026-12-01
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "docs/design/agent-teammates-captcha.md"
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/guidance.md"
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/opencode.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
  - "packages/teammate/behavior/capabilities/later/context.ts"
  - "packages/teammate/behavior/capabilities/later/index.ts"
  - "packages/teammate/behavior/capabilities/later/test/later.test.ts"
  - "packages/teammate/behavior/index.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: enriched
---

# fix(teammate): say when a captcha solve starts and how it went

[#12716](https://github.com/macro-inc/macro/pull/12716), merged 2026-12-01.

## Symptom

A running task looked stalled while it waited for a CAPTCHA check. The eventual result could also be delayed behind milestone throttling.

## Root cause

The capability did not emit explicit progress messages, and the ordinary milestone interval could suppress closely spaced updates.

## Fix

Use `tellRunningTask` for the start and outcome messages in the active task conversation. Report the observed result when the check finishes.

## How it was found

_not recorded_

## Prevention

Updated progress coverage in `teammate/behavior/capabilities/captcha/test/run.test.ts` and `capabilities/later/test/later.test.ts`.

## Prior art

None found.
