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
source: enriched
---

# fix(calendar): let Connect calendar on invites and drafts grant access

[#13371](https://github.com/macro-inc/macro/pull/13371), merged 2026-12-03.

## Symptom

Connect calendar on an invitation or agent draft could offer to add a second account when an existing inbox only needed calendar permission. Reconnect could also launch the wrong flow.

## Root cause

`calendar-invitation.tsx` used the add-inbox flow directly, and `DraftComposer.tsx` identified a reconnect target by address alone.

## Fix

Both connect actions use `useConnectCalendar` to request consent for an existing eligible inbox before offering a new account. Reconnect passes the target provider and link ID.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-thread/calendar-invitation.test.tsx` and `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx` cover the two surfaces.

## Prior art

- [#13062](https://github.com/macro-inc/macro/pull/13062): introduced existing-inbox calendar consent for Booking links.
