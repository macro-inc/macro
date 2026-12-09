---
pr: 8687
title: "fix(email): keep the calendar file dialog's card and close it on navigation"
date: 2026-10-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/components/calendar-file-preview.tsx"
  - "apps/web/src/features/email-message/views/email-message.test.tsx"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/features/email-thread/context/email-thread-view-context.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/queries/thread-source.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(email): keep the calendar file dialog's card and close it on navigation

[#8687](https://github.com/macro-inc/macro/pull/8687), merged 2026-10-24.

## Symptom

The email calendar attachment dialog lost card state on refresh, stayed open after navigating to Calendar, and mishandled cloud-reference invitations.

## Root cause

Every refresh rebuilt the groups consumed by `For` in `email-message.tsx`. The navigation callback did not close the dialog, and `toEmailThread` dropped `reference_url`.

## Fix

Key invitation cards by their primary ID and close the dialog before navigating to Calendar without restoring attachment focus. Preserve `reference_url` in `thread-source.ts` and send cloud references through normal attachment opening.

## How it was found

A review after merge found the dialog problems, and a browser walkthrough identified the dropped cloud-reference field.

## Prevention

`email-message.test.tsx`, `calendar-invitation.test.tsx`, and `queries/thread-source.test.ts` cover dialog behavior and the attachment projection.

## Prior art

- [#8650](https://github.com/macro-inc/macro/pull/8650): Introduced the calendar attachment dialog.
- [#7461](https://github.com/macro-inc/macro/pull/7461): Introduced Outlook reference attachment behavior that depended on the missing field.
