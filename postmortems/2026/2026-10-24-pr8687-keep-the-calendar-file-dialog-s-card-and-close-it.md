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
source: backfilled
---

# fix(email): keep the calendar file dialog's card and close it on navigation

[#8687](https://github.com/macro-inc/macro/pull/8687), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8650 opens a message's calendar file (`.ics`) as a dialog showing the event the message already describes. A review after merge found three problems with it:

- The dialog rendered its cards with `<For>`, so every thread refresh rebuilt the invitation groups and remounted the card. That reset anything open in it, such as View your day.
- Open in calendar left the dialog open over the email. When Calendar was already open in another split, the dialog covered the email split and pulled focus back to it.
- An Outlook cloud-reference `.ics` has no bytes, so the dialog had nothing to download.

Walking the third case in the browser showed it was never reachable: `toEmailThread` copied attachment fields by name and dropped `reference_url`. So since #7461 the thread view has never treated an Outlook cloud attachment as a cloud reference.

## Fix

- **Stable card** (`email-message.tsx`): the dialog keys its cards by `group.primary.id` with `<Key>`, as the inline invitation list already does, so a refresh updates the same card in place.
- **Close on navigation**: `renderInvitation` takes an optional `onNavigate`, and the email thread's invitation card calls it before Open in calendar runs. The dialog closes first and skips focus restore (`CalendarFilePreview`'s new `restoreFocus`), so focus goes to the calendar rather than back to the email. Closing it any other way still returns focus to the attachment chip. RSVP, View your day and Download keep the dialog open, because they do not leave the email.
- **Cloud references skip the dialog**: a calendar file with a `reference_url` goes to the host like any other attachment, and the host already opens the Outlook page for references.
- **Projection fix** (`thread-source.ts`): `toEmailThread` now carries `reference_url`. The GraphQL mapper already did.
- Agent guide: the calendar section describes the card staying across refreshes, Open in calendar closing the dialog (including with Calendar in another split) and cloud-reference files.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/views/email-message.test.tsx`
- `apps/web/src/features/email-thread/calendar-invitation.test.tsx`
- `apps/web/src/features/email-thread/queries/thread-source.test.ts`

## Prior art

_not recorded_
