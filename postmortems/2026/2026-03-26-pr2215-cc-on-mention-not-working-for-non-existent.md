---
pr: 2215
title: "fix(email): CC on mention not working for non-existent contacts"
date: 2026-03-26
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): CC on mention not working for non-existent contacts

[#2215](https://github.com/macro-inc/macro/pull/2215), merged 2026-03-26.

## Symptom

Mentioning someone in an email reply could silently fail to add them to CC.

## Root cause

In `block-email/component/BaseInput.tsx`, the CC update ran only when the mention address matched a loaded entry in `recipientOptions()`.

## Fix

Use `convertContactInfoToEmailRecipient` when there is no matching option. Add the resolved or constructed recipient to CC and show the success toast.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
