---
pr: 6999
title: "fix(email): match the scheduled-send Cancel button to other app buttons"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/email-schedule-summary.tsx"
severity: user-facing
source: backfilled
---

# fix(email): match the scheduled-send Cancel button to other app buttons

[#6999](https://github.com/macro-inc/macro/pull/6999), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Cancel button in the scheduled-send bar used the `xs` size and `accent` variant, so its bold white label sat on 4px of padding in a 20px pill. It now uses the default variant at `sm` (24px tall, 8px padding, muted medium-weight label that brightens on hover), like the app's other Cancel buttons. The mobile toolbar's schedule summary shares the button and picks up the same change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
