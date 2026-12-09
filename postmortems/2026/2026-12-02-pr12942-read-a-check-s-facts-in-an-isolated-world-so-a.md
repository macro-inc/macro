---
pr: 12942
title: "fix(teammate): read a check's facts in an isolated world, so a page can't fake its widget gone"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/isolated.ts"
  - "packages/teammate/behavior/capabilities/captcha/page.ts"
  - "packages/teammate/behavior/capabilities/captcha/solve.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
severity: user-facing
source: enriched
---

# fix(teammate): read a check's facts in an isolated world, so a page can't fake its widget gone

[#12942](https://github.com/macro-inc/macro/pull/12942), merged 2026-12-02.

## Symptom

The browser integration could incorrectly report that a page check had disappeared.

## Root cause

The verification read used page-controlled JavaScript state, so the page could affect the result.

## Fix

Perform the verification reads in a browser-isolated execution context, using the shared reader in `isolated.ts`. Apply that boundary when detecting check state and confirming its disappearance.

## How it was found

_not recorded_

## Prevention

Add isolation coverage in `packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts`.

## Prior art

None found.
