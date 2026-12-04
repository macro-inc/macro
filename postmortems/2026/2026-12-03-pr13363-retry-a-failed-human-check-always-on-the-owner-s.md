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
source: backfilled
---

# fix(teammate): retry a failed human check, always on the owner's word, and wake on every hand-back

[#13363](https://github.com/macro-inc/macro/pull/13363), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A teammate signing up for a site met an Enterprise reCAPTCHA image grid. The token solve didn't clear it, and the image fallback clicked one tile by eye, then ran out of turns. The teammate then refused to try again, even when its owner explicitly asked. The prompts told it to stop and never retry, and nothing let an owner's "try again" through.

When the owner took over the screen to clear a check for the teammate, the hand-back woke it only if one of its steps had been refused during the drive. A teammate that had asked for help never learned the check was done.

## Fix

- **Bounded retries**
  - A check that a fresh challenge may clear is retried by the agent itself: it reloads the page and calls `solveCaptcha` again.
  - Each page (origin and path) gets 3 tries in 30 minutes, counted on disk in `captcha/tries.ts`. After that the check goes to a person (`tooManyTries`).
  - Kinds no solver takes, spending caps and refused runs go to a person at once.
  - `next` says how many tries are left.
  - A try counts only once its harness run has started. A ledger that can't be read or written is noted on the span and never blocks a solve.
- **The owner's retry is always honoured**
  - `solveCaptcha` takes `ownerAsked: true`, which restarts the page's tries once its run has started.
  - The agent sets this flag itself, so it is guarded by the prompts only.
  - `guidance.md`, `hand-off.md` and the module docs now say to try again when the owner asks.
- **Grid solving**
  - The fallback is told to have the solver read a tile grid first, click every tile it answers, and read the grid again when new tiles fade in.
  - Its turn cap goes from 6 to 10, so the worst case rises from about $0.75 to about $1.25.
- **Every hand-back wakes the agent**
  - The wake says control is back, whether its steps were refused during the drive, and whether it had asked for the take-over.
  - A human-check hand-off records the ask (`screen.ask`). The ask stands for two hours.
  - When neither applies, the wake says there is nothing it must do and it may end without a word.
  - Taking control still wakes nothing.
- **Docs and tests**
  - Docs updated: `captcha/DESIGN.md`, `docs/design/agent-screen.md`, `browser/DESIGN.md` and `PROMPTS.md`.
  - Tests cover the try ledger, the retry and hand-off texts, three failed tries followed by an owner's ask, and each kind of hand-back wake.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/captcha/test/fallback.test.ts`
- `packages/teammate/behavior/capabilities/captcha/test/handoff.test.ts`
- `packages/teammate/behavior/capabilities/captcha/test/run.test.ts`
- `packages/teammate/behavior/capabilities/captcha/test/tries.test.ts`
- `packages/teammate/behavior/capabilities/screen/test/control.test.ts`
- `packages/teammate/behavior/capabilities/screen/test/events.test.ts`
- `packages/teammate/behavior/prompt/test/prompts.test.ts`

## Prior art

_not recorded_
