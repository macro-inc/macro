---
pr: 136
title: "fix: email forwarding behavior"
date: 2025-11-14
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/createEmailFormState.ts"
severity: user-facing
source: enriched
---

# fix: email forwarding behavior

[#136](https://github.com/macro-inc/macro/pull/136), merged 2025-11-14.

## Symptom

Selecting Forward in the email composer did not insert the original message. The composer also blocked sends with a blank body.

## Root cause

`createEmailFormState.ts` switched the reply type without sending an append command to the editor. `BaseInput.tsx` guarded sending with a trimmed-body length check.

## Fix

Capture the editor in `createEmailFormState` and dispatch `APPEND_PREVIOUS_EMAIL_COMMAND` when the reply type becomes Forward. Keep quote state in the form and initialize it from the draft HTML. In `BaseInput`, remove the empty-body guard and keep the pending-send and upload guards.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
