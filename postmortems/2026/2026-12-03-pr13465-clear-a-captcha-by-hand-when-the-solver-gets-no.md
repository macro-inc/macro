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
source: backfilled
---

# fix(teammate): clear a CAPTCHA by hand when the solver gets no token

[#13465](https://github.com/macro-inc/macro/pull/13465), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The vision fallback ran only after the page rejected a token. When CapSolver could not solve the check, timed out, or refused the task, the agent gave up on a check it could still clear itself. Traces also could not tell a Google "sorry" page apart from a challenge inside a site.

Tracked from the CAPTCHA investigation (Herdr t5jt), findings F4 and G8.

## Fix

- An unsolvable, timed-out, or failed solve now hands the check to the fallback. The fallback ticks the box and clears the picture grid. A blocked key or a spent balance still ends the solve.
- The solve span records `captcha.page_kind` (`google_sorry` or `other`) and `captcha.data_s`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/captcha/test/outcome.test.ts`

## Prior art

_not recorded_
