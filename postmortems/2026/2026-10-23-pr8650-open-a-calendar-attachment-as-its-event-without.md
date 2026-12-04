---
pr: 8650
title: "fix(email): open a calendar attachment as its event without saving it to Drive"
date: 2026-10-23
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/attachment-action-adapter.test.ts"
  - "apps/web/src/features/email-message/attachment-action-adapter.ts"
  - "apps/web/src/features/email-message/components/attachment-pill.tsx"
  - "apps/web/src/features/email-message/components/calendar-file-preview.tsx"
  - "apps/web/src/features/email-message/core/email-message.ts"
  - "apps/web/src/features/email-message/views/email-message.test.tsx"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/email-thread/context/email-thread-view-context.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): open a calendar attachment as its event without saving it to Drive

[#8650](https://github.com/macro-inc/macro/pull/8650), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Clicking the `.ics` attachment of a forwarded event opened "No preview available for …" with only Share and Download, and quietly left a Drive file named after the event in the recipient's My Files. Found in the persona walkthrough on dev on October 23. Every attachment open asks email_service for a Drive document (`GET /email/attachments/{id}/document_id`); Macro has no viewer for calendar files, so the Drive copy could only show that empty viewer.

## Fix

```
attachment pill click
  ├─ calendar file, message shows an event card → dialog with that card + Download .ics
  ├─ calendar file Macro could not read (no card)
  │     → GET /email/attachments/{id} (authorized URL, no Drive document) → save the file
  └─ any other file → unchanged: Drive document → open in a split
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/attachment-action-adapter.test.ts`
- `apps/web/src/features/email-message/views/email-message.test.tsx`

## Prior art

_not recorded_
