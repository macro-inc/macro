---
pr: 756
title: "fix(email): Send email w/o marking as done & button UI"
date: 2025-12-23
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Send email w/o marking as done & button UI

[#756](https://github.com/macro-inc/macro/pull/756), merged 2025-12-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Updates the UI of the send button for email threads to match that of channels
- Removes marking email thread as done after sending reply as default
- Swaps keybinds for sending email and marking as done and just sending the email
- Removes dropdown

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
