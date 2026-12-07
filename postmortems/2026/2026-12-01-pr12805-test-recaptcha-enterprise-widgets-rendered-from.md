---
pr: 12805
title: "fix(teammate): test reCAPTCHA Enterprise widgets rendered from script, and trace what applying a token did"
date: 2026-12-01
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
  - "packages/teammate/behavior/capabilities/captcha/mcp.ts"
  - "packages/teammate/behavior/capabilities/captcha/page.ts"
  - "packages/teammate/behavior/capabilities/captcha/solve.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): test reCAPTCHA Enterprise widgets rendered from script, and trace what applying a token did

[#12805](https://github.com/macro-inc/macro/pull/12805), merged 2026-12-01.

## Symptom

An automated sign-up stalled after the CAPTCHA step because Continue stayed disabled.

## Root cause

The affected runtime image predated the fix for script-rendered Enterprise widgets. The traces did not distinguish a completed verification from a missing page completion signal.

## Fix

Add a local Enterprise sign-up fixture and report completion outcomes in the CAPTCHA application span. Measure the elapsed time after the last tool answer in `captcha/index.ts`.

## How it was found

_not recorded_

## Prevention

`packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts` covers the fixture and `run.test.ts` covers timing telemetry.

## Prior art

None found.
