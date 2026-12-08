---
pr: 13465
title: "fix(teammate): clear a CAPTCHA by hand when the solver gets no token"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/fallback.ts"
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/outcome.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): clear a CAPTCHA by hand when the solver gets no token

[#13465](https://github.com/macro-inc/macro/pull/13465), merged 2026-12-03.

## Symptom

A CAPTCHA attempt could end prematurely when the solver returned no result. The solve trace did not distinguish unusual-traffic pages from embedded challenges.

## Root cause

The orchestration only reached its fallback for a limited set of challenge outcomes and did not record the page classification.

## Fix

Update outcome handling in `captcha/index.ts` and `fallback.ts` so recoverable no-result cases reach the fallback. Record the page classification in the solve span.

## How it was found

The CAPTCHA investigation identified the missing no-result branch and diagnostic field.

## Prevention

Added outcome classification coverage in `packages/teammate/behavior/capabilities/captcha/test/outcome.test.ts`.

## Prior art

None found.
