---
pr: 13371
title: "fix(calendar): let Connect calendar on invites and drafts grant access"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): let Connect calendar on invites and drafts grant access

[#13371](https://github.com/macro-inc/macro/pull/13371), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

An invitation card's **Connect calendar**, shown when the viewer has no calendar, and an agent event draft's, shown when the calendar it asked for belongs to an account that's gone, always connected a new account. So someone whose inbox only lacks calendar access was offered a second account. Both now use `useConnectCalendar`, as Booking links does since #13062: the viewer's own inbox without working calendar access gets its consent, primary first, and a new account connects only when there is no such inbox. The draft's **Reconnect calendar**, shown when the requested calendar's inbox lost access, passed only that inbox's address, so it also opened the account chooser and started a new connection; it now passes the inbox's provider and link id, as the setup banner does.

One case changes on purpose. When an agent draft names a removed account's calendar and the primary inbox's grant has expired, Connect calendar now reconnects the primary inbox, where #7398 had it connect a new account; connecting another account stays in Calendar's settings menu. The invitation test now mounts the card under the query and user providers the thread view has, which the shared hook reads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/calendar-invitation.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx`

## Prior art

_not recorded_
