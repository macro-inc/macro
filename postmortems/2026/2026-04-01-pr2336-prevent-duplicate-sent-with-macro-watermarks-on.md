---
pr: 2336
title: "fix(email): prevent duplicate Sent with Macro watermarks on failed validation"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
severity: user-facing
source: enriched
---

# fix(email): prevent duplicate Sent with Macro watermarks on failed validation

[#2336](https://github.com/macro-inc/macro/pull/2336), merged 2026-04-01.

## Symptom

An email could include multiple sent-with watermarks after earlier send attempts failed validation.

## Root cause

`Compose.tsx` and `BaseInput.tsx` appended a Lexical watermark before validation. An early return could bypass cleanup, leaving a node that accumulated on retries.

## Fix

Append the watermark after validation in the compose and reply send handlers. Call `cleanupWatermark` when the reply body cannot be prepared.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
