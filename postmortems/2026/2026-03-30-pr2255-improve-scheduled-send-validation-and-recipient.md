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
source: backfilled
---

# fix(email): improve scheduled send validation and recipient handling

[#2255](https://github.com/macro-inc/macro/pull/2255), merged 2026-03-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Disable schedule send button when no recipients**: The `EmailDateSelector` is now disabled when the email has no recipients across to/cc/bcc fields, preventing users from scheduling emails with nobody to send to.
- **Fix "Failed to schedule message Draft required" error**: `hasDraftContent` now considers recipients as valid draft content, so emails with recipients but no subject/body can still be saved as drafts and scheduled. Previously this failed because an empty body + empty subject meant no draft was created.
- **Auto-unschedule on last recipient removal**: A reactive effect watches total recipient count and automatically unschedules the message when all recipients are removed from a previously scheduled email.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
