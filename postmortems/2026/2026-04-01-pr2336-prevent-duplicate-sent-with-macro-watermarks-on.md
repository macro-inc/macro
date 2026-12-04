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
source: backfilled
---

# fix(email): prevent duplicate Sent with Macro watermarks on failed validation

[#2336](https://github.com/macro-inc/macro/pull/2336), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Moves watermark (`-- Sent with Macro`) insertion to after all validation checks in both `Compose.tsx` (new email) and `BaseInput.tsx` (thread reply)
- Previously, the watermark was appended to the Lexical editor tree *before* validation. If validation failed (e.g. missing subject/recipients), the early return skipped the cleanup call, leaving an orphaned `WatermarkNode` in the editor. Each subsequent send attempt would append another watermark, resulting in duplicate signatures in the sent email.
- Now the watermark is only inserted once we're committed to sending, and the `!prepared` fallback path also calls `cleanupWatermark()` as a safety net.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
