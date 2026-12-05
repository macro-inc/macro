---
pr: 4085
title: "fix(email): autofocus To and align body placeholder in mobile compose"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/component/compose/ComposeRecipients.tsx"
  - "js/app/packages/block-email/constants.ts"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(email): autofocus To and align body placeholder in mobile compose

[#4085](https://github.com/macro-inc/macro/pull/4085), merged 2026-06-15.

## Symptom

On iOS, opening email compose from Create did not bring up the keyboard for the To field. The body placeholder also sat below the caret.

## Root cause

The prior delayed focus happened outside the create gesture. The placeholder in `ComposeBody.tsx` retained an offset and paragraph margins.

## Fix

`runCreateAction` requests focus during the email create gesture and uses the stable To input ID supplied through `ComposeRecipients` and `RecipientSelector`. `ComposeBody` removes the placeholder's left offset and paragraph margins.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
