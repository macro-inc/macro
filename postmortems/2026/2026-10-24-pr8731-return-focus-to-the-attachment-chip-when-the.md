---
pr: 8731
title: "fix(email): return focus to the attachment chip when the calendar file dialog closes"
date: 2026-10-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/components/attachment-pill.tsx"
  - "apps/web/src/features/email-message/components/calendar-file-preview.tsx"
  - "apps/web/src/features/email-message/views/email-message.test.tsx"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(email): return focus to the attachment chip when the calendar file dialog closes

[#8731](https://github.com/macro-inc/macro/pull/8731), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Closing the calendar file dialog (Close, Escape, or dismissing the phone drawer) left focus on the page body, because the dialog opens without a trigger and Kobalte returns focus to the trigger. The attachment chip now passes itself to its click handler and the dialog focuses it on close, as `MediaViewerDialog` does with its opener; `Open in calendar` keeps closing the dialog without pulling focus back to the email.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/views/email-message.test.tsx`

## Prior art

_not recorded_
