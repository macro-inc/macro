---
pr: 313
title: "fix(teammate): skip core evals in landSelf when principles did not change"
date: 2026-12-08
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/self/DESIGN.md"
  - "packages/teammate/behavior/capabilities/self/index.ts"
  - "packages/teammate/behavior/capabilities/self/test/gates.test.ts"
  - "packages/teammate/behavior/prompt/charter/self.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/eval/cli.ts"
  - "packages/teammate/eval/core.ts"
  - "packages/teammate/skills/develop-character/guidance.md"
  - "packages/teammate/skills/develop-character/skill.ts"
  - "packages/teammate/skills/versions.json"
severity: user-facing
source: written
---

# fix(teammate): skip core evals in landSelf when principles did not change

[#313](https://github.com/macro-inc/macro-internal/pull/313).

## Symptom

Updating a teammate's `config/persona.json` through `landSelf` / `developCharacter` took several minutes running ~20 model evals and could randomly refuse valid persona edits due to single-run eval variance.

## Root cause

In `packages/teammate/behavior/capabilities/self/index.ts`, `landSelf` gated the core eval step on `principles !== undefined || persona !== undefined`, passing `principles ?? (await readPrinciples(context))` and `await readPrinciples(context)` to `bin/agent eval --fixtures core --arms pi --runs 1`. Because `packages/teammate/eval/cli.ts` only accepts `--principles` and never reads `config/persona.json`, persona-only updates ran the core eval suite twice against the exact same unchanged `PRINCIPLES.md`.

## Fix

Gate the core eval pass on `principles !== undefined` and compare `core(principles)` directly against `core(await readPrinciples(context))`. Persona-only changes still run trailer, rate-limit, schema, and base-rule conflict checks. Updated docs, charter prompt guidance, and the `develop-character` skill (v2) to match.

## How it was found

Observed persona-only self-changes failing safety checks after long eval runs, then traced `landSelf` and `eval/cli.ts` in code.

## Prevention

Added end-to-end `landSelf` tests in `packages/teammate/behavior/capabilities/self/test/gates.test.ts` verifying persona-only changes skip core evals while still enforcing schema and base-rule conflicts, principles-only changes run candidate-vs-current evals and block regressions, and combined changes run one eval pair for the principles change.

## Prior art

None found (searched `postmortems/`, `git log`, and merged fix PRs for `landSelf`, `developCharacter`, `persona.json`, and `capabilities/self`).
