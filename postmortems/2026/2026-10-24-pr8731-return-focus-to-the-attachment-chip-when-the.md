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
source: enriched
---

# fix(email): return focus to the attachment chip when the calendar file dialog closes

[#8731](https://github.com/macro-inc/macro/pull/8731), merged 2026-10-24.

## Symptom

Closing an email's calendar attachment dialog left keyboard focus on the page body.

## Root cause

The dialog opened without a trigger element for its default focus restoration to target.

## Fix

The attachment pill passes its element to the open handler. `calendar-file-preview.tsx` returns focus to that chip on dismissal and skips restoration when opening Calendar.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-message/views/email-message.test.tsx` covers the calendar attachment interaction.

## Prior art

- [#8650](https://github.com/macro-inc/macro/pull/8650): introduced the calendar attachment preview being dismissed.
