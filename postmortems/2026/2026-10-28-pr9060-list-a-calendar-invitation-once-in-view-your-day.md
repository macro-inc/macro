---
pr: 9060
title: "fix(email): list a calendar invitation once in View your day"
date: 2026-10-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/calendar-invitation-day.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation-day.tsx"
  - "apps/web/src/features/email-thread/queries/invitation-conflict.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(email): list a calendar invitation once in View your day

[#9060](https://github.com/macro-inc/macro/pull/9060), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

After Add to calendar on a shared event card (a forwarded event email), View your day listed the event twice: once as a `This invitation` line with the email's time, and again as a highlighted row in the day's schedule, which is the copy just added. Invitation cards share the same agenda (`CalendarInvitationDay`), and an invitation the viewer holds is on their calendar too, so they showed the same pair. The line was rendered unconditionally above the day's occurrences, which already include the viewer's copy.

## Fix

Once the day's list contains the viewer's own occurrence (the card's resolved event id and occurrence key) at the time the card shows, that row is the invitation: it keeps its highlight, its own time and title, and is marked `This invitation`.

```
before                                   after
Your day                                 Your day
[This invitation  Fri, Oct 30 · 5–5:30]  4:00–4:30  Standup
4:00–4:30  Standup                       [5:00–5:30  Review  This invitation]
[5:00–5:30  Review]
```

The separate line now appears only while that row is not in the list, so the invitation's time is never lost:

- the time can't be read (the existing "unresolved" message),
- the calendar request failed, is paused offline, or is still syncing,
- the copy is past the first 20 events shown,
- the card shows a different time than the copy: a counter-proposal, or an email newer than the calendar's sync (`displayedInvitation` keeps the email's time then). The copy stays highlighted in its slot, as before, without the label.

While the day is actually loading, only `Loading calendar…` shows, so the line doesn't appear and then vanish.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/calendar-invitation-day.test.tsx`

## Prior art

_not recorded_
