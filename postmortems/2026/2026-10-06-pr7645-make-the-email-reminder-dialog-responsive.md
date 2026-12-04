---
pr: 7645
title: "fix(reminders): make the email reminder dialog responsive"
date: 2026-10-06
area: "reminders"
crates:
  - "web"
paths:
  - "apps/web/src/features/reminders/components/email-reminder-form.tsx"
  - "apps/web/src/features/reminders/views/email-reminder-composer-loading.test.tsx"
  - "apps/web/src/features/reminders/views/email-reminder-composer.tsx"
  - "apps/web/src/features/reminders/views/email-reminder-menu.tsx"
  - "apps/web/src/lib/queries/reminders/email-followup-query.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.ts"
  - "docs/AGENT_GUIDE/reminders.md"
severity: user-facing
source: enriched
---

# fix(reminders): make the email reminder dialog responsive

[#7645](https://github.com/macro-inc/macro/pull/7645), merged 2026-10-06.

## Symptom

The H shortcut on an email opened a loading dialog before the reminder picker. Save and remove kept it open through background refreshes.

## Root cause

The picker waited for reminder lookup and the write flow awaited unrelated refetches before dismissal.

## Fix

Render `EmailReminderForm` immediately and gate writes on lookup readiness, with inline retry. Use fresh cached reminder data when available and close on mutation confirmation, making undo available immediately.

## How it was found

Intercepted browser requests reproduced lookup and refresh delays.

## Prevention

Test loading and retry in `email-reminder-composer-loading.test.tsx` and cache, write, and undo behavior in the reminder query tests.

## Prior art

None found.
