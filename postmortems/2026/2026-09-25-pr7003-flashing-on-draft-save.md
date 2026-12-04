---
pr: 7003
title: "fix(email): flashing on draft save"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/primitives/email-message-body.test.ts"
  - "apps/web/src/features/email-message/primitives/email-message-body.ts"
  - "apps/web/src/features/email-thread/views/email-participants.test.tsx"
  - "apps/web/src/features/email-thread/views/email-participants.tsx"
severity: user-facing
source: enriched
---

# fix(email): flashing on draft save

[#7003](https://github.com/macro-inc/macro/pull/7003), merged 2026-09-25.

## Symptom

Email content could flash after a draft autosave refreshed the thread.

## Root cause

`email-message-body.ts` reacted to replaced message objects even when the body inputs were equivalent.

## Fix

The body memo compares rendering inputs so refreshes preserve the body and its image resources. `email-participants.tsx` also uses keyed rendering for the participant list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-message/primitives/email-message-body.test.ts` verifies resource reuse across equivalent snapshots, and `apps/web/src/features/email-thread/views/email-participants.test.tsx` covers the participant view.

## Prior art

None found.
