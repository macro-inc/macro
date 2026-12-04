---
pr: 4187
title: "fix(email): shorten send toast and show error on failed undo"
date: 2026-06-18
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
severity: user-facing
source: enriched
---

# fix(email): shorten send toast and show error on failed undo

[#4187](https://github.com/macro-inc/macro/pull/4187), merged 2026-06-18.

## Symptom

A failed Undo Send could still reopen the email composer or remove the sent reply from the thread, while reporting that sending was cancelled.

## Root cause

`undoSend` relied on catch handling, but `unscheduleMessage` returns an error result for non-success HTTP responses.

## Fix

`Compose.tsx` and `BaseInput.tsx` check `isErr()` before reverting the UI and show a failure toast for an error. The new-thread send toast now lasts eight seconds.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
