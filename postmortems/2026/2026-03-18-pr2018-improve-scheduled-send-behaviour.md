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
source: enriched
---

# fix(email): Improve scheduled send behaviour

[#2018](https://github.com/macro-inc/macro/pull/2018), merged 2026-03-18.

## Symptom

An email with a scheduled send time could still be submitted for immediate delivery. A draft save could also remove its existing schedule.

## Root cause

Scheduling shared the draft upsert endpoint, where an omitted send time could affect the schedule. The composer and send handlers did not consistently guard against immediate send when scheduled.

## Fix

The email composer uses `PUT /email/drafts/scheduled/{id}` for scheduling, and the draft upsert leaves schedules alone when send time is absent. `BaseInput.tsx`, `Compose.tsx`, and `ComposeEmailInput.tsx` guard submission or send controls while a schedule exists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
