---
pr: 12715
title: "fix(teammate): run the callback of a reCAPTCHA rendered from script"
date: 2026-12-01
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates-captcha.md"
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/page.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
severity: user-facing
source: enriched
---

# fix(teammate): run the callback of a reCAPTCHA rendered from script

[#12715](https://github.com/macro-inc/macro/pull/12715), merged 2026-12-01.

## Symptom

A script-rendered reCAPTCHA could remain incomplete after the browser capability reported success.

## Root cause

The capability's completion path assumed the widget declared its callback in markup.

## Fix

`captcha/page.ts` updates completion handling for script-rendered widgets. The starter template receives the corresponding compatibility change.

## How it was found

A development reproduction showed the checkbox and Continue button remained unchanged after the capability reported completion.

## Prevention

`packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts` and `fixture.ts` add coverage for a script-rendered widget.

## Prior art

None found.
