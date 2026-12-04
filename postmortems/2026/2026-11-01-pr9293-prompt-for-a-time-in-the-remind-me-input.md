---
pr: 9293
title: "fix(reminders): prompt for a time in the Remind me input placeholder"
date: 2026-11-01
area: "reminders"
crates:
  - "web"
paths:
  - "apps/web/src/features/reminders/components/email-reminder-form.tsx"
  - "docs/agent-guide/reminders.md"
severity: user-facing
source: enriched
---

# fix(reminders): prompt for a time in the Remind me input placeholder

[#9293](https://github.com/macro-inc/macro/pull/9293), merged 2026-11-01.

## Symptom

The email Remind me placeholder looked like a request to enter reminder text, even though the field expects a time.

## Root cause

`EmailReminderForm` used the thread subject in its placeholder.

## Fix

Replace it with a time-entry example in `email-reminder-form.tsx`. The thread subject remains available as the dialog description.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
