---
pr: 8654
title: "fix(calendar): make locked composer pills look and act disabled"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventDateTimeRangeFields.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): make locked composer pills look and act disabled

[#8654](https://github.com/macro-inc/macro/pull/8654), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

When a viewer may not change an event's details (a guest without modify rights, or a snapshot copy), the composer disables the Repeats, meeting link and location pills, but they looked exactly like active pills, hover included; only the tooltip and the line under the pills said they were locked. The Event kind and Calendar pills, read-only on every edit, still opened a one-option list for that locked guest. Found during the walkthrough for #8627 and again in the persona walkthrough on dev on October 23.

## Fix

- **Disabled pills look disabled.** The composer's shared pill class (`EventPropertyPills.tsx`) adds `disabled:opacity-50`, the same dimming the composer's native date and time inputs already use, and `disabled:pointer-events-none`, so a disabled pill shows no hover tint. The `LockedField` wrapper still receives the pointer, so its tooltip keeps explaining the lock on desktop; touch devices keep the line under the pills.
- **The date and time pills too.** The start and end pills in `EventDateTimeRangeFields.tsx` share the pill look and lock with the other details, so they get the same treatment; without it the top row looked editable above dimmed pills.
- **Event kind and Calendar are disabled while the details are locked.** On any other edit they keep opening their one value as a read-only list, as #8627 left them. For a locked viewer they are disabled and wrapped in `LockedField` like the other locked pills, on desktop and in the phone sheet.
- `docs/agent-guide/calendar.md` says so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`

## Prior art

_not recorded_
