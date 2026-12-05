---
pr: 1973
title: "fix(email): Saving blank drafts"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: enriched
---

# fix(email): Saving blank drafts

[#1973](https://github.com/macro-inc/macro/pull/1973), merged 2026-03-16.

## Symptom

The email composer saved drafts that contained only a generated reply or forward subject.

## Root cause

The guards in `BaseInput.tsx` and `Compose.tsx` treated any non-blank subject as draft content.

## Fix

Both callers now use `hasDraftContent()` in `block-email/util/prepareEmailBody.ts`. A generated subject alone fails the check, while a body, an attachment, or an ordinary subject is sufficient.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
