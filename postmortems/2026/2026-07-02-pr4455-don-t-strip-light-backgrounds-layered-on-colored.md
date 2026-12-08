---
pr: 4455
title: "fix(email): don't strip light backgrounds layered on colored elements"
date: 2026-07-02
area: "email"
crates: []
paths:
  - "js/app/packages/core/email/tests/transform-email-colors.test.ts"
  - "js/app/packages/core/email/transform-email-colors.ts"
severity: user-facing
source: enriched
---

# fix(email): don't strip light backgrounds layered on colored elements

[#4455](https://github.com/macro-inc/macro/pull/4455), merged 2026-07-02.

## Symptom

Some HTML email buttons displayed a solid colored shape with invisible text.

## Root cause

`stripContentBackgrounds` removed light button fills even when the parent had a retained colored background matching the text.

## Fix

In `transform-email-colors.ts`, check for a remaining ancestor background before stripping a light fill. Preserve the light layer over colored content while continuing to remove page-like backgrounds.

## How it was found

_not recorded_

## Prevention

`core/email/tests/transform-email-colors.test.ts` covers page-like fills, colored backgrounds, and light fills nested over retained backgrounds.

## Prior art

None found.
