---
pr: 2146
title: "fix(email): improve mobile email rendering \u2014 scale wide HTML, tighten spacing"
date: 2026-03-24
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
severity: user-facing
source: backfilled
---

# fix(email): improve mobile email rendering — scale wide HTML, tighten spacing

[#2146](https://github.com/macro-inc/macro/pull/2146), merged 2026-03-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Scale wide HTML emails on mobile**: Emails with HTML content wider than the viewport now scale down to fit using CSS `zoom`. Prevents horizontal overflow/clipping of rich HTML emails
- **Tighten subject-to-message spacing**: Reduced the gap between the email subject line and the first message on both desktop and mobile.
- **Smaller mobile subject font**: Reduced the mobile subject heading from `text-3xl` to `text-2xl` for better proportions on small screens.
- **Hide subject from mobile top bar**: The email subject no longer populates the top navigation bar on mobile, since it's already shown inline.
- **Collapse header icon**: Replaced the X icon in the expanded message header with a caret-up icon, matching the caret-down used to expand.
- **Tighten 'to' spacing in message header**: Reduced padding around the 'to' text between sender and recipients.

Before:


After:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
