---
pr: 2018
title: "fix(email): Improve scheduled send behaviour"
date: 2026-03-18
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
  - "js/app/packages/block-email/component/createEmailFormState.ts"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/draft.rs"
severity: user-facing
source: backfilled
---

# fix(email): Improve scheduled send behaviour

[#2018](https://github.com/macro-inc/macro/pull/2018), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Disable send when scheduled**: Send button (and `cmd+enter` / `shift+cmd+enter` hotkeys) are disabled when a scheduled send time is set. A tooltip explains why on hover.
- **Use dedicated scheduling endpoint**: Scheduling now uses `PUT /email/drafts/scheduled/{id}` instead of piggybacking on the draft upsert endpoint. `setSendTime` no longer triggers a draft save.
- **Backend guard**: The draft upsert endpoint no longer touches `email_scheduled_messages` when `send_time` is not provided, preventing draft saves from accidentally deleting the schedule.
- **Archive on schedule**: Threads are automatically marked as done when a message is scheduled.
- **Failsafe**: `onSubmit`/`sendEmail` early-return if a send time is set, preventing accidental immediate sends.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
