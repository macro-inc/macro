---
pr: 2255
title: "fix(email): improve scheduled send validation and recipient handling"
date: 2026-03-30
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: enriched
---

# fix(email): improve scheduled send validation and recipient handling

[#2255](https://github.com/macro-inc/macro/pull/2255), merged 2026-03-30.

## Symptom

Scheduling an email with recipients but no subject or body could fail with “Draft required.” Scheduling was also available without recipients, and removing the last recipient could leave a schedule set.

## Root cause

The draft predicate ignored recipients, while the scheduling control and form updates lacked a zero-recipient guard.

## Fix

In `prepareEmailBody.ts`, `hasDraftContent` now counts recipients. `Compose.tsx` and `BaseInput.tsx` pass the total, clear the schedule when it reaches zero, and disable the date selector through `ComposeEmailInput.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1973](https://github.com/macro-inc/macro/pull/1973): Introduced the draft-content predicate that this fix extends.
