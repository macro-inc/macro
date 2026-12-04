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
source: enriched
---

# fix(email): open a calendar attachment as its event without saving it to Drive

[#8650](https://github.com/macro-inc/macro/pull/8650), merged 2026-10-23.

## Symptom

Opening a forwarded calendar attachment showed an unavailable preview and created an unwanted Drive file.

## Root cause

The attachment action always asked for a Drive document before opening a viewer, and calendar files had no document viewer.

## Fix

Detect calendar files with `isCalendarFile`. Show the existing event card in `calendar-file-preview.tsx` when available, or download the attachment directly through `attachment-action-adapter.ts`.

## How it was found

A development walkthrough observed the unavailable preview and the resulting Drive file.

## Prevention

Add direct-download and event preview coverage in `attachment-action-adapter.test.ts` and `views/email-message.test.tsx`.

## Prior art

- [#8155](https://github.com/macro-inc/macro/pull/8155): Earlier fix to recognize calendar attachments when choosing their icon.
