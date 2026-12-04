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
source: backfilled
---

# fix(email): shorten undo-send window to 5 seconds

[#5035](https://github.com/macro-inc/macro/pull/5035), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shortens the frontend undo-send window for email messages to 5 seconds.

The undo window is the duration of the "Email sent" toast that carries the **Undo** action:

- `Compose.tsx` (new-thread compose): 8s → 5s
- `BaseInput.tsx` (thread reply): 10s → 5s

Both paths now use a consistent 5-second window.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
