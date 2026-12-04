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
source: backfilled
---

# fix(teammate): say when a captcha solve starts and how it went

[#12716](https://github.com/macro-inc/macro/pull/12716), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

`solveCaptcha` blocks an agent's task run for up to five minutes (one OpenCode solver run), and nothing reached the person waiting on the task, so the agent looked stuck. Asking the agent to say it in the prompt isn't a guarantee, and its outcome milestone right after a start milestone would be held back by the ten-minute milestone rule anyway.

## Fix

- `later`: `tellRunningTask` posts a line to the conversation of the task whose run is under way (one task runs at a time, so it is the caller's; with none, e.g. a shell, nobody is told). It goes through the task's normal report path as a milestone recorded in the digest, but always posted: the ten-minute rule stays for the run's own updates.
- `captcha`: after detection finds a supported check and the browser lease is held, and before `startRun`, `solveCaptcha` posts "Working through a human check on <host>; this takes a few minutes." After the run (or a refused start) it posts a short outcome line ("Got past the human check on <host>.", or "Couldn't get past … on my own; a person has to complete it." for hand-offs). The hand-off `next` wording is unchanged, so the agent still tells its owner how to take over. A line that can't be posted never stops the solve; its delivery is on the span (`captcha.start_line`, `captcha.outcome_line`).
- Chose code over prompt instructions so the line is guaranteed; the agent is told not to repeat either line (module docs, `guidance.md`).
- Tests: the start line is posted before the solver run starts and the outcome after; nothing is posted and no run starts with no challenge; a `tellRunningTask` line is posted one minute after a milestone.
- Docs: captcha `DESIGN.md`, `guidance.md` (prompt snapshot updated), `docs/design/agent-teammates-captcha.md`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/captcha/test/opencode.test.ts`
- `packages/teammate/behavior/capabilities/captcha/test/run.test.ts`
- `packages/teammate/behavior/capabilities/later/test/later.test.ts`

## Prior art

_not recorded_
