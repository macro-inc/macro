---
pr: 1227
title: "fix(email): Refreshing thread rendering"
date: 2026-01-28
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/MacroSignatureButton.tsx"
severity: user-facing
source: enriched
---

# fix(email): Refreshing thread rendering

[#1227](https://github.com/macro-inc/macro/pull/1227), merged 2026-01-28.

## Symptom

On a refresh, a paid user's email composer could briefly display the default signature. The email top bar could also briefly show the account holder's name before switching to “Me.”

## Root cause

`EmailContent` in `Email.tsx` rendered while user context was loading. `MacroSignatureButton.tsx` also checked paid access before the user context was ready.

## Fix

`EmailContent` gates the thread and compose branches on completion of user-context loading. `MacroSignatureButton` requires both a loaded user context and the absence of paid access before showing the button.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
