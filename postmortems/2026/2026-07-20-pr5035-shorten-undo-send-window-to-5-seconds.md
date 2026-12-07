---
pr: 5035
title: "fix(email): shorten undo-send window to 5 seconds"
date: 2026-07-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/compose/Compose.tsx"
severity: user-facing
source: enriched
---

# fix(email): shorten undo-send window to 5 seconds

[#5035](https://github.com/macro-inc/macro/pull/5035), merged 2026-07-20.

## Symptom

The Email sent toast offered Undo for eight seconds on new mail and ten seconds on replies.

## Root cause

`EmailCompose` and `BaseInput` used different toast durations.

## Fix

Set both toast durations to five seconds in `Compose.tsx` and `BaseInput.tsx`. These toasts provide the Undo action.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
